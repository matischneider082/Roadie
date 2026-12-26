# Self-hosted Roadie

One Linux x86-64 image contains the browser player at `/app/`, the instrument packs, a Rust
audio worker, the native `roadie-mcp` companion and a FastMCP Streamable HTTP endpoint at `/mcp`.
It needs no managed account. Use `/healthz` to see the Git revision, catalog counts and relay mode.

Start with [Make music with Roadie MCP](workflows.md) for a playable tab, sound changes,
note editing and export. MCP clients can read the same guide at `roadie://guide/workflows`
and pick the `arrange_tab` or `shape_track` prompt.

Server arrangements live in the mounted project directory. They work without a running desktop.
The web player keeps its own songs on the player's device. A one-use link lets the player
import a separate copy. Opening the web player gives the server no access to browser songs.
The optional native relay controls a running Linux desktop session.

## Connect privately

Bind the container to loopback. To reach it from other devices on your tailnet, choose a free
HTTPS port in [Tailscale Serve](https://tailscale.com/kb/1312/serve) and inspect existing routes
first. On an enrolled host, the example below adds a background route on port 9443.

```sh
tailscale serve status
tailscale serve --bg --https=9443 http://127.0.0.1:8765
```

Use the HTTPS origin printed by Serve for `ROADIE_PUBLIC_URL` before starting the container
so the tool can give the player clickable import links. If omitted, links use a relative path.
Set this to a trusted origin only. The server never guesses it from forwarded host headers.
Use the same origin for the browser and MCP client.

| Path | Purpose | Access |
|---|---|---|
| `/app/` | Web player | Anyone who can reach the service |
| `/healthz` | Revision and counts | Anyone who can reach the service |
| `/mcp` | Streamable HTTP | Private bearer token |
| `/project-import` | POST one revision into the player | Single-use import credential |

Keep the port private. Serve manages HTTPS. No client CA or SSH tunnel is needed. Restrict
access with tailnet policy. Leave Funnel off. To retire this particular route use
`tailscale serve --https=9443 off` on its host.

Set the client's server URL to the origin plus `/mcp`. Use its secret store for the bearer
credential. For a Python check using the dependencies below, set `ROADIE_URL` to the origin
and `ROADIE_TOKEN_FILE` to a local private file containing the operator token.

```python
import asyncio
import os
from pathlib import Path
from fastmcp import Client

async def main():
    token = Path(os.environ["ROADIE_TOKEN_FILE"]).read_text().strip()
    async with Client(os.environ["ROADIE_URL"].rstrip("/") + "/mcp", auth=token) as client:
        result = await client.call_tool("search_presets", {"query": "guitar", "limit": 3})
        print(result.structured_content)

asyncio.run(main())
```

## Build

From a clean checkout, install [the Linux and web build prerequisites](../../README.md#build-it),
[uv](https://docs.astral.sh/uv/), Python 3.13, [crane](https://github.com/google/go-containerregistry/tree/main/cmd/crane)
and the GitHub CLI. The script fetches missing release packs with `gh` and checks the committed
hashes. The build uses the local Rust toolchain, npm lockfile and uv lockfile.

```sh
version=$(git rev-parse --short=12 HEAD)
services/tones/build-image.sh
export ROADIE_IMAGE="roadie:$version"
image="target/roadie-$version.tar"
```

The tagged Docker archive travels between servers. Check its SHA-256
sum before loading it. The label `org.opencontainers.image.revision` holds the full Git commit.
Keep the previous archive to roll back by substituting its tag. Never put credentials in the build
directory or image. The runtime uses no music APIs.

## Run with Docker

Keep the token file private. Generate it once per host and set the MCP client's authorization
header to `Bearer` followed by a space and its contents. Restart the service after rotation.

```sh
docker load --input "$image"
install -d -m 700 "$HOME/.config/roadie-tones"
export ROADIE_TOKEN_FILE="$HOME/.config/roadie-tones/token"
test -s "$ROADIE_TOKEN_FILE" || (umask 077; python3 -c 'import secrets; print(secrets.token_urlsafe(40))' > "$ROADIE_TOKEN_FILE")
export ROADIE_UID=$(id -u) ROADIE_GID=$(id -g)
export ROADIE_PROJECTS_DIR="$HOME/.local/share/roadie-tones/projects"
install -d -m 700 "$ROADIE_PROJECTS_DIR"
docker compose -f services/tones/compose.yaml up -d
```

On the host itself, open [Roadie](http://127.0.0.1:8765/app/) or use
`http://127.0.0.1:8765/mcp` for Streamable HTTP. Outside the host use the Serve address above.

### Relay a native session

On the desktop host, open Roadie and enable its AI link. With the same UID and runtime directory,
use the additional Compose file. This lets authenticated clients read and change the session,
including editing notes and sounds. Leave the override out when using the catalogue and server projects alone.

```sh
docker compose -f services/tones/compose.yaml -f services/tones/desktop.yaml up -d
```

The companion uses the existing private socket. It never starts a GUI from the container.
Test with `get_studio` before editing. Use `choose_sound` with a returned tone id on a desktop
built from the same revision. A missing or switched-off desktop cannot process calls. Discovery
of native tools alone does not establish that a player is connected.

### Personal VPS without Docker daemon access

With `crane`, [udocker](https://github.com/indigo-dc/udocker), Python 3, curl and user systemd,
run `services/tones/install-user.sh "$image"`. The installer generates a token if absent, imports
the same image filesystem and checks the revision. Set `ROADIE_RELAY=1` when installing on the
desktop host to attach the private socket folder. Use `systemctl --user status roadie-tones`.
User services start at boot if login lingering is enabled. Stop with
`systemctl --user disable --now roadie-tones`. udocker runs as the login user and provides
less isolation than Docker. Use it only for a trusted image in a private account.

## Storage and operations

The operator token grants full access to this single-user library and any enabled desktop
relay. Anyone with an import link and network access can redeem it once. Keep links private.
The browser removes the credential from the address and sends it in a same-origin request
header only after confirmation. Avoid logging request headers, bodies or tool results.

Both installers mount a private writable directory at `/data`. The user service uses
`~/.local/share/roadie-tones/projects`. Keep it outside the checkout and image. Each project
stores its current document and one previous version in `projects.sqlite3`. Use SQLite's
backup API or stop the service before copying the directory. Keep this database on local
storage. Separate hosts have independent libraries. Retain the same mount on image upgrades.

## Architecture and checks

- `server.py` authenticates the Streamable HTTP endpoint and mounts the catalogue, server
  projects and optional native proxy. The web player uses cross-origin isolation for audio.
- `catalog.py` handles read-only search, recording evidence and matched previews.
  `tabs.py` parses bounded inline tab text. `projects.py` defines validated tool inputs,
  structured project results, prompts and the guide. `storage.py` compares revisions inside
  SQLite updates. An edit only commits after all its fields pass.
- `worker.py` runs at most two Rust workers at once with a 20-second timeout. The worker
  receives JSON on stdin and only the instrument directory in its environment. The
  [Rust operations](../../crates/rh-ai/src/bin/roadie-tones/studio.rs) reuse Roadie's session,
  note parser, sound design, rendering and MIDI export.
- The [MCP tool specification](https://modelcontextprotocol.io/specification/2025-11-25/server/tools)
  describes tool schemas and annotations. The server flags reads, additions and potentially
  destructive edits separately. Annotations guide clients. Token checks, explicit project ids
  and revision checks enforce access and editing boundaries.

From the repository root, run the isolated edit suite after building the worker. The second
suite uses a running server and checks discovery, authentication, docs, previews and web assets
without writing any projects. `ROADIE_URL` defaults to the local service.

```sh
cargo build --release --locked -p rh-ai --bin roadie-tones
uv run --project services/tones --locked python services/tones/test_projects.py
export ROADIE_TOKEN_FILE="$HOME/.config/roadie-tones/token"
uv run --project services/tones --locked python services/tones/test_server.py
```
