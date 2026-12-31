#!/usr/bin/env bash
# Install the same archive on a personal Linux VPS with a user systemd and no Docker daemon access.
set -euo pipefail
archive=${1:?Pass the Docker image archive from build-image.sh}
revision=$(tar -xOf "$archive" manifest.json | python3 -c 'import json,sys; print(json.load(sys.stdin)[0]["Config"])')
[[ $revision =~ ^sha256:[0-9a-f]{64}$ ]]
revision=$(tar -xOf "$archive" "$revision" | python3 -c 'import json,sys; print(json.load(sys.stdin)["config"]["Labels"]["org.opencontainers.image.revision"])')
[[ $revision =~ ^[0-9a-f]{40}$ ]]
version=${revision:0:12}
config="$HOME/.config/roadie-tones"
units="$HOME/.config/systemd/user"
install -d -m 0700 "$config" "$HOME/.local/share/roadie-tones/projects"
# Keep the configured origin across image upgrades.
origin=${ROADIE_PUBLIC_URL:-}
if [[ -z $origin && -f "$config/runtime.env" ]]; then
  origin=$(sed -n 's/^ROADIE_PUBLIC_URL=//p' "$config/runtime.env")
fi
[[ $origin != *[[:space:]]* ]] || { echo 'Invalid ROADIE_PUBLIC_URL' >&2; exit 1; }
mkdir -p "$units"
if [[ ! -f $config/token ]]; then
  (umask 077; python3 -c 'import secrets; print(secrets.token_urlsafe(40))' > "$config/token")
fi
runtime=$(command -v udocker)
name=roadie-$version
if [[ ! -d ${UDOCKER_DIR:-$HOME/.udocker}/containers/$name ]]; then
  # udocker import takes a flattened filesystem. Preserve the image settings in the unit below.
  crane export - - < "$archive" | udocker import - "roadie:$version"
  udocker create --name="$name" "roadie:$version"
fi
cat > "$config/runtime.env" <<ENV
ROADIE_REVISION=$revision
ROADIE_HOST=127.0.0.1
ROADIE_DATA=/data
ROADIE_PUBLIC_URL=$origin
ROADIE_TOKEN_FILE=/run/secrets/roadie
ROADIE_WEB=/opt/roadie/web
ROADIE_INSTRUMENTS=/opt/roadie/instruments
ROADIE_RELAY=${ROADIE_RELAY:-0}
PYTHONPATH=/opt/roadie/packages
PYTHONDONTWRITEBYTECODE=1
HOME=/tmp
PATH=/usr/local/bin:/usr/bin:/bin
XDG_RUNTIME_DIR=/run
PORT=8765
ENV
link=
if [[ ${ROADIE_RELAY:-0} == 1 ]]; then
  link="--volume=%t/roadie:/run/roadie"
fi
cat > "$units/roadie-tones.service" <<UNIT
[Unit]
Description=Roadie FastMCP and web player ($version)

[Service]
ExecStartPre=/usr/bin/mkdir -p -m 0700 %t/roadie
ExecStart=$runtime run --nobanner --user=%U:%G --workdir=/opt/roadie --env-file=%h/.config/roadie-tones/runtime.env --volume=%h/.local/share/roadie-tones/projects:/data --volume=%h/.config/roadie-tones/token:/run/secrets/roadie $link $name /usr/local/bin/python /opt/roadie/server.py
Restart=on-failure
RestartSec=5
TimeoutStopSec=15

[Install]
WantedBy=default.target
UNIT
systemctl --user daemon-reload
systemctl --user enable roadie-tones.service
systemctl --user restart roadie-tones.service
curl -fsS --retry 35 --retry-delay 2 --retry-connrefused --max-time 5 \
  http://127.0.0.1:8765/healthz | python3 -c 'import json,sys; health=json.load(sys.stdin); assert health["revision"] == sys.argv[1]; print(health)' "$revision"
