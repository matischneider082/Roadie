#!/usr/bin/env node
/**
 * Opens the web app: builds it when something has changed, serves it on this computer only, and
 * shows it in the default browser. The "Start web app" files and start-web-app.sh run this.
 *
 *   node scripts/start-web.mjs [--no-open]     ROADIE_PORT picks another port than 5199
 */
import { spawn, spawnSync } from 'node:child_process';
import { createReadStream, existsSync, readdirSync, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { delimiter, dirname, extname, join, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const web = join(root, 'apps', 'web');
const dist = join(web, 'dist');
/** Too large to be copied into every build, so they are served from where they are. */
const instruments = join(root, 'assets', 'instruments');
const port = Number(process.env.ROADIE_PORT) || 5199;
const address = `http://localhost:${port}/`;

const TYPES = {
  '.css': 'text/css; charset=utf-8',
  '.html': 'text/html; charset=utf-8',
  '.ico': 'image/x-icon',
  '.js': 'text/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.png': 'image/png',
  '.svg': 'image/svg+xml',
  '.ttf': 'font/ttf',
  '.txt': 'text/plain; charset=utf-8',
  '.wasm': 'application/wasm',
  '.webmanifest': 'application/manifest+json; charset=utf-8',
  '.woff2': 'font/woff2',
};

// ---------------------------------------------------------------- building

/** Time of the latest change to any file in these places. */
function latestChange(places) {
  let latest = 0;
  for (const place of places) {
    if (!existsSync(place)) continue;
    const info = statSync(place);
    if (!info.isDirectory()) {
      latest = Math.max(latest, info.mtimeMs);
      continue;
    }
    for (const entry of readdirSync(place, { withFileTypes: true })) {
      if (entry.name === 'target' || entry.name === 'node_modules') continue;
      latest = Math.max(latest, latestChange([join(place, entry.name)]));
    }
  }
  return latest;
}

/** npm comes with Node, beside the program on Windows and in the neighbouring lib folder elsewhere. */
function findNpm() {
  const here = dirname(process.execPath);
  const inside = join('node_modules', 'npm', 'bin', 'npm-cli.js');
  const places = [here, join(here, '..', 'lib'), '/usr/lib', '/usr/local/lib', '/opt/homebrew/lib'];
  return places.map((place) => join(place, inside)).find((file) => existsSync(file));
}

/** Run one of our tools with this same Node. True when it went well. */
function run(script, args, folder = root) {
  // Tools that start "node" themselves have to find it, even when it is not on the PATH.
  const PATH = `${dirname(process.execPath)}${delimiter}${process.env.PATH ?? process.env.Path ?? ''}`;
  const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => name.toUpperCase() !== 'PATH'));
  return spawnSync(process.execPath, [script, ...args], { cwd: folder, stdio: 'inherit', env: { ...env, PATH } }).status === 0;
}

function build() {
  if (!existsSync(join(web, 'node_modules', 'vite'))) {
    console.log('  Fetching what the web app is built with. This needs the internet, once.\n');
    const npm = findNpm();
    if (!npm) return 'npm was not found. It comes with Node.js; on some systems it is a package of its own.';
    if (!run(npm, ['ci', '--no-audit', '--no-fund'], web)) {
      return 'What the web app is built with could not be fetched. Check the internet connection, then try again.';
    }
  }
  const core = join(web, 'public', 'roadie.wasm');
  if (!existsSync(core) || latestChange([join(root, 'crates')]) > statSync(core).mtimeMs) {
    if (!run(join(root, 'scripts', 'build-wasm.mjs'), ['--allow-stale'])) {
      return 'The sound engine did not build. The reason is written above.';
    }
  }
  const vite = join(web, 'node_modules', 'vite', 'bin', 'vite.js');
  if (!run(vite, ['build', '--logLevel', 'warn'], web)) return 'The page did not build. The reason is written above.';
  return null;
}

/** Make sure there is something to serve. False when there is not. */
function prepare() {
  const page = join(dist, 'index.html');
  const sources = ['src', 'public', 'build', 'index.html', 'vite.config.ts', 'package-lock.json'].map((f) => join(web, f));
  const changed = latestChange([...sources, join(root, 'crates'), join(root, 'assets', 'fonts')]);
  const built = existsSync(page) ? statSync(page).mtimeMs : 0;
  if (built > changed) return true;
  console.log(built ? '  Something has changed. Building the web app again...\n' : '  Building the web app for the first time. This takes a minute or two.\n');
  const problem = build();
  if (!problem) return true;
  console.error(`\n  ${problem}`);
  if (built) console.error('  The version from before is used instead.');
  return built > 0;
}

// ---------------------------------------------------------------- serving

/** The file an address stands for, or null. Nothing but the built app and the instruments is ever served. */
function fileFor(url) {
  let path;
  try {
    path = decodeURIComponent(new URL(url, address).pathname);
  } catch {
    return null;
  }
  const pack = /^\/instruments\/([a-z0-9-]{1,64}\.rhpack)$/.exec(path)?.[1];
  if (pack) return isFile(join(instruments, pack)) ? join(instruments, pack) : null;
  const file = resolve(dist, `.${path.endsWith('/') ? `${path}index.html` : path}`);
  const inside = file.startsWith(dist + sep);
  return inside && isFile(file) ? file : null;
}

const isFile = (file) => existsSync(file) && statSync(file).isFile();

function answer(request, response) {
  if (request.method !== 'GET' && request.method !== 'HEAD') {
    response.writeHead(405, { Allow: 'GET, HEAD' }).end();
    return;
  }
  const file = fileFor(request.url ?? '/');
  if (!file) {
    response.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' }).end('There is nothing here.');
    return;
  }
  const { size, mtime } = statSync(file);
  response.writeHead(200, {
    'Content-Type': TYPES[extname(file).toLowerCase()] ?? 'application/octet-stream',
    'Content-Length': size,
    // How the page notices that an instrument it has kept is out of date.
    'Last-Modified': mtime.toUTCString(),
    // Files in assets have their contents in their name; everything else may be a new version.
    'Cache-Control': file.startsWith(join(dist, 'assets') + sep) ? 'max-age=31536000, immutable' : 'no-cache',
    'X-Content-Type-Options': 'nosniff',
    'X-Roadie': 'web',
  });
  if (request.method === 'HEAD') response.end();
  else createReadStream(file).on('error', () => response.destroy()).pipe(response);
}

/** Only for this computer: neither address can be reached from the network. */
function listen(host) {
  return new Promise((done) => {
    const server = createServer(answer);
    server.once('error', (error) => done(error));
    server.listen(port, host, () => done(null));
  });
}

async function alreadyRunning() {
  try {
    const reply = await fetch(address, { method: 'HEAD', signal: AbortSignal.timeout(1500) });
    return reply.headers.get('x-roadie') === 'web';
  } catch {
    return false;
  }
}

function open() {
  if (process.argv.includes('--no-open')) return;
  const quietly = { stdio: 'ignore', detached: true };
  // "start" is part of cmd; its first quoted argument is a window title.
  // With its folder: Windows would also take a cmd.exe that lies in the project.
  const cmd = join(process.env.SystemRoot ?? 'C:\\Windows', 'System32', 'cmd.exe');
  const opened = process.platform === 'win32'
    ? spawn(cmd, ['/c', 'start', '""', address], { ...quietly, windowsVerbatimArguments: true })
    : spawn(process.platform === 'darwin' ? '/usr/bin/open' : 'xdg-open', [address], quietly);
  opened.on('error', () => console.log(`  Open this address in your browser: ${address}`));
  opened.unref();
}

console.log('\n  Roadie in the browser\n');
if (await alreadyRunning()) {
  console.log(`  It is running already: ${address}`);
  open();
} else if (!prepare()) {
  process.exitCode = 1;
} else {
  const error = await listen('127.0.0.1');
  if (error) {
    console.error(
      error.code === 'EADDRINUSE'
        ? `  Another program is using port ${port}. Close it, then try again.`
        : `  The web app could not be started: ${error.message}`,
    );
    process.exitCode = 1;
  } else {
    // Browsers try this one first for "localhost"; computers without IPv6 do without it.
    await listen('::1');
    console.log(`  Ready: ${address}`);
    console.log('  Keep this window open while you play. Close it to stop.\n');
    open();
  }
}
