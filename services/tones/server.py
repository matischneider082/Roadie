"""Self-hosted Roadie. The token protects MCP. The web player uses local browser storage."""

import asyncio
import hashlib
import json
import os
import secrets
import shutil
import subprocess
import unicodedata
from functools import lru_cache
from pathlib import Path
from typing import Annotated, Literal

from fastmcp import FastMCP
from fastmcp.client.transports import StdioTransport
from fastmcp.exceptions import ToolError
from fastmcp.server import create_proxy
from fastmcp.server.auth import AccessToken, TokenVerifier
from fastmcp.utilities.types import Audio
from pydantic import Field
from starlette.responses import JSONResponse, RedirectResponse
from starlette.staticfiles import StaticFiles

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
ENGINE = (
    os.getenv("ROADIE_ENGINE")
    or shutil.which("roadie-tones")
    or str(ROOT / "target/release/roadie-tones")
)
PACKS = Path(os.getenv("ROADIE_INSTRUMENTS", ROOT / "assets/instruments"))
WEB = Path(os.getenv("ROADIE_WEB", ROOT / "apps/web/dist"))
RELAY = os.getenv("ROADIE_RELAY") == "1"
REVISION = os.getenv("ROADIE_REVISION", "development")


def engine(*args: str) -> bytes:
    """Fixed operations only. Keep credentials and unrelated environment out of the worker."""
    try:
        return subprocess.run(
            [ENGINE, *args],
            stdin=subprocess.DEVNULL,
            capture_output=True,
            env={"ROADIE_INSTRUMENTS": str(PACKS)},
            timeout=20,
            check=True,
        ).stdout
    except (OSError, subprocess.SubprocessError) as exc:
        raise ToolError(
            "Roadie's Rust audio worker could not complete this request."
        ) from exc


def normalize(text: str) -> str:
    return "".join(
        c for c in unicodedata.normalize("NFKD", text.casefold()) if c.isalnum()
    )


def build_index():
    songs = json.loads(engine("catalog"))
    refs = json.loads((HERE / "references.json").read_text(encoding="utf-8"))
    parts = {}
    records = []
    for song in songs:
        ref = refs.pop(song["parts"][0]["tone"])
        for part in song["parts"]:
            parts[part["tone"]] = (song, part, ref)
        records.append((normalize(song["title"]), normalize(song["artist"]), song))
    if refs:
        raise ValueError("References do not match the Rust catalog")
    return records, parts


RECORDS, PARTS = build_index()
RENDERS = asyncio.Semaphore(2)
Tone = Annotated[str, Field(pattern=r"^song-[0-9]{3,}-[0-9]+$", max_length=32)]


class PrivateRelay(TokenVerifier):
    """One operator, one randomly generated bearer credential, held outside the image."""

    def __init__(self, token: bytes):
        super().__init__()
        self.expected = hashlib.sha256(token).digest()

    async def verify_token(self, token: str) -> AccessToken | None:
        if secrets.compare_digest(
            hashlib.sha256(token.encode()).digest(), self.expected
        ):
            return AccessToken(
                token=token, client_id="roadie-player", scopes=["roadie"]
            )
        return None


def auth():
    path = os.getenv("ROADIE_TOKEN_FILE")
    if not path:
        raise RuntimeError("Set ROADIE_TOKEN_FILE to a private bearer credential file")
    token = Path(path).read_text(encoding="utf-8").strip()
    if len(token) < 32:
        raise RuntimeError(
            "Set a strong private bearer token of at least 32 characters"
        )
    return PrivateRelay(token.encode())


mcp = FastMCP(
    "Roadie",
    auth=auth(),
    instructions="Search by song or artist, then use a returned tone id. Previews play original test notes. "
    "Desktop tools, when present, control a connected native Roadie session. Check get_studio first.",
)

if RELAY:
    # Never auto-launch a GUI inside a server container. The app controls its own permission switch.
    bridge = os.getenv("ROADIE_BRIDGE") or shutil.which("roadie-mcp")
    if not bridge:
        raise RuntimeError("ROADIE_RELAY needs the roadie-mcp companion")
    transport = StdioTransport(
        command=bridge,
        args=[],
        keep_alive=False,
        env={"ROADIE_APP": "", "XDG_RUNTIME_DIR": os.environ["XDG_RUNTIME_DIR"]},
    )
    mcp.mount(create_proxy(transport, name="Roadie desktop"))


def lookup(tone: str):
    if tone not in PARTS:
        raise ToolError("Unknown song tone. Use search_songs to find a valid id.")
    return PARTS[tone]


@mcp.tool
def search_songs(
    query: Annotated[str, Field(max_length=120)] = "",
    offset: Annotated[int, Field(ge=0)] = 0,
    limit: Annotated[int, Field(ge=1, le=25)] = 10,
) -> dict:
    """Search by title or artist. Leave query empty to page through all songs and part ids."""
    words = [normalize(w) for w in query.split()]
    words = [w for w in words if w]
    if query.strip() and not words:
        raise ToolError("Use at least one letter or number.")
    hits = [
        (t, a, song) for t, a, song in RECORDS if all(w in t or w in a for w in words)
    ]
    if words:
        phrase = "".join(words)
        hits.sort(key=lambda hit: phrase not in hit[:2])
    return {
        "total": len(hits),
        "songs": [s for _, _, s in hits[offset : offset + limit]],
    }


@lru_cache(maxsize=64)
def details(tone: str) -> dict:
    return json.loads(engine("get", tone))


@mcp.tool
def get_song_tone(tone: Tone) -> dict:
    """Return playable settings, performance advice and evidence. Clip measurements describe the full mix."""
    song, part, ref = lookup(tone)
    info = details(tone)
    return {
        "title": song["title"],
        "artist": song["artist"],
        **part,
        "settings": info["settings"],
        "modelledSubstitutes": info["modelledSubstitutes"],
        "evidence": "full-mix preview from 0 seconds"
        if "seconds" in ref
        else "provisional playing cues",
        "reference": ref,
        "revision": REVISION,
    }


@mcp.tool
def export_song_tone(tone: Tone) -> dict:
    """Return the contents of a .rhsound.json file for Roadie's My sounds importer."""
    lookup(tone)
    return details(tone)["file"]


@lru_cache(maxsize=12)
def render(tone: str, version: str) -> bytes:
    return engine("preview", tone, version)


@mcp.tool
async def preview_song_tone(
    tone: Tone, version: Literal["tuned", "base"] = "tuned"
) -> Audio:
    """Hear a five-second stereo WAV. Compare tuned and factory versions at matched loudness."""
    lookup(tone)
    async with RENDERS:
        wave = await asyncio.to_thread(render, tone, version)
    return Audio(data=wave, format="wav")


@mcp.custom_route("/healthz", methods=["GET"])
async def health(_request):
    return JSONResponse(
        {
            "revision": REVISION,
            "songs": len(RECORDS),
            "tones": len(PARTS),
            "relay": RELAY,
        }
    )


class PlayerFiles(StaticFiles):
    async def get_response(self, path, scope):
        response = await super().get_response(path, scope)
        # SharedArrayBuffer for the audio worklet requires cross-origin isolation.
        response.headers["Cross-Origin-Opener-Policy"] = "same-origin"
        response.headers["Cross-Origin-Embedder-Policy"] = "require-corp"
        return response


def application():
    app = mcp.http_app(path="/mcp", stateless_http=True)
    if WEB.is_dir():
        app.mount("/app/instruments", PlayerFiles(directory=PACKS))
        app.mount("/app", PlayerFiles(directory=WEB, html=True))
        app.add_route("/", lambda _: RedirectResponse("/app/"))
    return app


if __name__ == "__main__":
    import uvicorn

    uvicorn.run(
        application(),
        host=os.getenv("ROADIE_HOST", "127.0.0.1"),
        port=int(os.getenv("PORT", "8765")),
        proxy_headers=False,
    )
