# Build from source

You need [Rust](https://rustup.rs) for the core and the desktop app, and [Node.js](https://nodejs.org) 22 or newer as well for the browser app. The Rust version is pinned in `rust-toolchain.toml`, and `rustup` fetches it automatically.

Desktop clip export runs `ffmpeg` from your path. MP4 export uses libx264 and AAC. The optional [clip integration test](workspace.md#run-focused-tests) also runs `ffprobe`. The rest of Roadie builds and runs without these programs.

Open the [Roadie repository](https://github.com/matischneider082/Roadie), select **Code**, then copy its HTTPS clone URL. Replace `REPOSITORY_URL` below with that address.

```
git clone REPOSITORY_URL Roadie
cd Roadie
```

## What each system needs

**Windows**: the "Desktop development with C++" part of Visual Studio Build Tools. The Rust installer offers to fetch it.

**macOS**: the command-line tools, with `xcode-select --install`.

**Linux** (Debian, Ubuntu and relatives):

```
sudo apt install build-essential pkg-config libasound2-dev libssl-dev libwayland-dev libxkbcommon-dev libxkbcommon-x11-0
```

## The desktop app

```
cargo run --release -p roadie
```

The first build takes several minutes, up to a quarter of an hour on a laptop. Instead you can double-click `Start desktop app.cmd` on Windows or `Start desktop app.command` on macOS, or run `./start-desktop-app.sh` on Linux. They build what has changed and open the app.

The code for macOS and Linux is compiled and tested on GitHub. No person has used the app there yet, so expect surprises, and please report them.

To let AI apps reach your own build, build the small program they start as well:

```
cargo build --release -p roadie --bins
```

## The browser app

```
cd apps/web
npm ci
npm run dev
```

This builds the core as WebAssembly, then serves the page on your computer only, at the address it prints. The page changes while you edit it. `Start web app.cmd` on Windows, `Start web app.command` on macOS and `./start-web-app.sh` on Linux build the finished version and open it.

The desktop app serves the same built web bundle to guests and companion controllers in a live session. Run `npm run build` in `apps/web` before hosting a session from your own build.

To try it without a MIDI controller, add `?guitar=jamstik` to the address while developing. Then type `guitar.strum([0, 2, 0, 0, 0, 2])` in the browser's console.

The development and preview servers send `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy: require-corp`. On static hosts without those headers, the offline worker adds them to the page on subsequent visits. On a secure, cross-origin isolated page the audio worklet reads live MIDI from shared memory at the start of each block. Until isolation is available, Roadie uses the worklet message port. The same port handles overflow, including note releases.

## Recorded instruments

They are too large for the repository. Without them everything works, and modelled instruments stand in. To have them, copy the `.rhpack` files from the [releases](https://github.com/matischneider082/Roadie/releases) into `assets/instruments`, or [build them from the recordings](make-an-instrument-pack.md).

## This website

```
cd site
npm ci
npm run preview
```

It is made from `docs/guide`, `docs/develop` and `site`. The build stops when a link or a picture does not exist. [`site/README.md`](../../site/README.md) says more.

## Try a desktop preview

The [Desktop previews](https://github.com/matischneider082/Roadie/actions/workflows/desktop.yml) workflow packages a universal Mac app and a Linux x64 archive when the launchers or packaging recipe change. You can also run it by hand once the workflow is on the default branch.

Sign in to GitHub, open the run for the commit you trust and download the artifact for your system within seven days. Unzip the download first. Inside are a picture of the Play view and the archive to unpack as described in [Get Roadie](../guide/get-roadie.md#the-app). These builds use modelled sounds in place of the recorded instruments.

The checks open a window and test audio rendering offline. To try the actual audio device, run one of these from the unpacked Roadie folder with the volume low. The window should open, play a chord and close.

- macOS — `./Roadie.app/Contents/MacOS/roadie --smoke 3`
- Linux — `./roadie --smoke 3`

Then start Roadie normally, select your MIDI controller and check that notes start and stop cleanly.
