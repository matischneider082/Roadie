#!/bin/sh
# Builds the desktop app when something has changed, then starts it. For macOS and Linux; on Windows use
# "Start desktop app.cmd". On a Mac you can double-click "Start desktop app.command" instead.
set -u
cd "$(dirname "$0")" || exit 1

target=${CARGO_TARGET_DIR:-target}
# The program is called what its Cargo.toml says.
name=$(sed -n 's/^name = "\(.*\)"$/\1/p' apps/native/Cargo.toml | head -n 1)
app="$target/release/$name"

# rustup puts cargo here, and tells a terminal about it only when it is opened the next time.
PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
export PATH

if ! command -v cargo >/dev/null 2>&1; then
  if [ -x "$app" ]; then exec "$app" "$@"; fi
  cat >&2 <<'TEXT'

  Roadie has to be built once, and that needs Rust, which is not on this computer.

  1. Get it from https://rustup.rs with its suggested settings.
  2. Start this file again.

TEXT
  exit 1
fi

if [ -x "$app" ]; then
  echo "  Checking for changes..."
else
  echo
  echo "  Building Roadie for the first time. This can take a quarter of an hour."
  echo "  It only happens once. The app opens by itself when it is ready."
  echo
fi

# Both programs: the app, and the small one that AI apps start to reach it.
if ! cargo build --locked --release -p "$name" --bins; then
  echo >&2
  if [ ! -x "$app" ]; then
    echo "  Roadie did not build. The reason is written above." >&2
    echo "  Without an internet connection the first build cannot fetch what it needs." >&2
    if [ "$(uname -s)" = Darwin ]; then
      echo "  If it mentions a linker or xcrun, run: xcode-select --install" >&2
    else
      echo "  If it mentions ALSA, OpenSSL, Wayland, xkbcommon or pkg-config, install these first:" >&2
      echo "    Debian, Ubuntu   sudo apt install build-essential pkg-config libasound2-dev libssl-dev libwayland-dev libxkbcommon-dev libxkbcommon-x11-0" >&2
      echo "    Fedora           sudo dnf install gcc pkgconf-pkg-config alsa-lib-devel openssl-devel wayland-devel libxkbcommon-devel libxkbcommon-x11" >&2
      echo "    Arch             sudo pacman -S base-devel alsa-lib openssl wayland libxkbcommon libxkbcommon-x11" >&2
    fi
    exit 1
  fi
  echo "  The latest changes did not build, so the version from before is starting instead." >&2
  echo "  The reason is written above." >&2
fi

exec "$app" "$@"
