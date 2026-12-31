"""Read-only search, recording evidence and level-matched previews."""

import json
import unicodedata
from functools import lru_cache
from typing import Annotated, Literal

from fastmcp import FastMCP
from fastmcp.exceptions import ToolError
from fastmcp.utilities.types import Audio
from pydantic import Field

from worker import HERE, READ, REVISION, engine

catalog = FastMCP("Roadie catalogue", mask_error_details=True)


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
PRESETS = json.loads(engine("presets"))
Tone = Annotated[str, Field(pattern=r"^song-[0-9]{3,}-[0-9]+$", max_length=32)]


def lookup(tone: str):
    if tone not in PARTS:
        raise ToolError("Unknown song tone. Use search_songs to find a valid id.")
    return PARTS[tone]


@catalog.tool(title="Search songs and parts", annotations=READ, tags={"catalog"})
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


@catalog.tool(title="Inspect a song tone", annotations=READ, tags={"catalog"})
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


@catalog.tool(title="Export a song sound", annotations=READ, tags={"catalog"})
def export_song_tone(tone: Tone) -> dict:
    """Return the contents of a .rhsound.json file for Roadie's My sounds importer."""
    lookup(tone)
    return details(tone)["file"]


@lru_cache(maxsize=12)
def render(tone: str, version: str) -> bytes:
    return engine("preview", tone, version)


@catalog.tool(title="Compare a song tone", annotations=READ, tags={"catalog"})
def preview_song_tone(tone: Tone, version: Literal["tuned", "base"] = "tuned") -> Audio:
    """Hear a five-second stereo WAV. Compare tuned and factory versions at matched loudness."""
    lookup(tone)
    wave = render(tone, version)
    return Audio(data=wave, format="wav")


@catalog.tool(title="Search factory sounds", annotations=READ, tags={"catalog"})
def search_presets(
    query: Annotated[str, Field(max_length=100)] = "",
    offset: Annotated[int, Field(ge=0)] = 0,
    limit: Annotated[int, Field(ge=1, le=25)] = 10,
) -> dict:
    """Find factory sounds by instrument, name, category or description. Use id in create_track or edit_track."""
    words = [normalize(w) for w in query.split() if normalize(w)]
    if query.strip() and not words:
        raise ToolError("Use at least one letter or number.")
    hits = [
        p for p in PRESETS if all(w in normalize(" ".join(p.values())) for w in words)
    ]
    return {"total": len(hits), "presets": hits[offset : offset + limit]}
