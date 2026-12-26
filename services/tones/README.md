# Self-hosted Roadie

One Linux x86-64 image contains the browser player at `/app/`, the instrument packs, a Rust
audio worker, the native `roadie-mcp` companion and a FastMCP Streamable HTTP endpoint at `/mcp`.
It needs no managed account. Use `/healthz` to see the Git revision, catalog counts and relay mode.

The browser plays and stores projects on the player's device. The native tools control a separate
running Linux desktop session when explicitly connected. Opening the web player does not connect
a desktop or give the server access to a browser project.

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

The tagged Docker archive travels between servers. Transfer it over SSH and check its SHA-256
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
docker compose -f services/tones/compose.yaml up -d
```

Compose binds only to loopback. Use a private tunnel from the computer running the browser
or MCP client. The example assumes the SSH host alias is `studio`.

```sh
ssh -N -L 8765:127.0.0.1:8765 studio
```

Open [Roadie](http://127.0.0.1:8765/app/) or configure the client's Streamable HTTP URL as
`http://127.0.0.1:8765/mcp`. Loopback also gives browsers the secure context needed by the audio
worklet. The player and health endpoint need no token. Keep the port private.

### Relay a native session

On the desktop host, open Roadie and enable its AI link. With the same UID and runtime directory,
use the additional Compose file. This lets authenticated clients read and change the session,
including editing notes and sounds. Leave the override out on a catalog-only host.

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

## Use and verify

1. Call `search_songs` with a title or artist, or paginate with `offset` and `limit`.
2. Pass a returned part's `tone` to `get_song_tone` for settings, a playing cue and
   [recording evidence](../../docs/develop/songs-stations-and-drummers.md#evidence-and-interpretation).
3. Compare `preview_song_tone` with `version` set to `base` and `tuned`. The previews use the same
   original phrase with matched loudness and peak headroom.
4. Save the JSON object from `export_song_tone` as a `.rhsound.json` file and import it into My sounds.

Run these checks against a running service. For another local port, set `ROADIE_URL` to the base URL.

```sh
export ROADIE_TOKEN_FILE="$HOME/.config/roadie-tones/token"
uv run --project services/tones --locked python services/tones/test_server.py
```
