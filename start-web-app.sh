#!/bin/sh
# Builds the web app when something has changed, then opens it in the browser. For macOS and Linux; on Windows
# use "Start web app.cmd". On a Mac you can double-click "Start web app.command" instead.
set -u
cd "$(dirname "$0")" || exit 1

# Where installers put Node.js, and tell a terminal about it only when it is opened the next time.
PATH="$PATH:/usr/local/bin:/opt/homebrew/bin"
export PATH

if ! command -v node >/dev/null 2>&1; then
  cat >&2 <<'TEXT'

  The web app needs Node.js, which is not on this computer.

  1. Get the LTS version from https://nodejs.org, or from your system's packages.
  2. Start this file again.

TEXT
  exit 1
fi

exec node scripts/start-web.mjs "$@"
