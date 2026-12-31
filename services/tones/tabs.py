"""Read pasted ASCII tablature. One equal-width group of strings per 4/4 bar."""

import itertools
import re
from typing import Annotated

from fastmcp.exceptions import ToolError
from pydantic import BaseModel, ConfigDict, Field

GUITAR = (64, 59, 55, 50, 45, 40)
BASS = (43, 38, 33, 28)
PITCHES = ("C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B")
NATURAL = {"C": 0, "D": 2, "E": 4, "F": 5, "G": 7, "A": 9, "B": 11}


class Input(BaseModel):
    model_config = ConfigDict(extra="forbid", strict=True)


class Tab(Input):
    text: str = Field(
        min_length=1,
        max_length=32000,
        description="Aligned high-to-low ASCII rows with | bar lines. Separate systems with a blank line.",
    )
    tuning: list[Annotated[int, Field(ge=0, le=127)]] | None = Field(
        default=None,
        min_length=4,
        max_length=6,
        description="Open MIDI pitches from highest string to lowest, before capo. Defaults to standard 6-string guitar or 4-string bass.",
    )
    capo: int = Field(default=0, ge=0, le=12)
    start_bar: int = Field(default=1, ge=1, le=16000)
    velocity: int = Field(default=76, ge=1, le=127)
    length: float = Field(
        default=0.5,
        ge=0.02,
        le=4,
        description="Duration in quarter notes, shortened on the next attack of that string.",
    )


class Transcription(BaseModel):
    tuning: list[int]
    bars: int
    notes: list[dict]
    fingering: list[dict]
    warnings: list[str]


def parse_tab(tab: Tab) -> Transcription:
    systems = re.split(
        r"\n[ \t]*\n(?:[ \t]*\n)*", tab.text.strip().replace("\r\n", "\n")
    )
    count = len(systems[0].splitlines())
    tuning = tab.tuning or (GUITAR if count == 6 else BASS if count == 4 else None)
    if not tuning or len(tuning) != count:
        raise ToolError(
            "Supply six guitar or four bass rows, or provide 4–6 open MIDI pitches matching the rows, highest first."
        )
    if any(a <= b for a, b in itertools.pairwise(tuning)):
        raise ToolError("Enter tuning from the highest string to the lowest.")
    events = []
    warnings = [
        "Each |...| spans four beats. Column spacing estimates timing. Check it against the original rhythm."
    ]
    bars = 0
    for system in systems:
        rows = system.splitlines()
        if len(rows) != count:
            raise ToolError(
                "Keep the same number of strings in each system. Separate systems with a blank line."
            )
        widths = None
        for string, (row, key) in enumerate(zip(rows, tuning), 1):
            label, sep, body = row.strip().partition("|")
            label = label.strip()
            if not sep or not re.fullmatch(r"(?:[A-Ga-g][b#]?)?", label):
                raise ToolError(
                    f"String {string} needs an optional note label and a | before the frets."
                )
            if label:
                pitch = NATURAL[label[0].upper()] + {"": 0, "#": 1, "b": -1}[label[1:]]
                if pitch % 12 != key % 12:
                    raise ToolError(
                        f"String {string} label disagrees with tuning. Check high-to-low order or supply tuning explicitly."
                    )
            cells = body.removesuffix("|").split("|")
            sizes = list(map(len, cells))
            if not all(sizes) or (widths is not None and sizes != widths):
                raise ToolError(
                    f"Align every bar line and pad rests with dashes. Check string {string}."
                )
            widths = sizes
            for pos, cell in enumerate(cells):
                bar = tab.start_bar + bars + pos
                if len(cell) > 128 or not re.fullmatch(r"[0-9 xXhHpP~/\\-]+", cell):
                    raise ToolError(
                        f"Bar {bar}, string {string} needs plain frets and dashes, up to 128 columns. Spell out bends, repeats and other ornaments as notes."
                    )
                if (
                    re.search(r"[xX]", cell)
                    and "Muted strikes (x) are silent." not in warnings
                ):
                    warnings.append("Muted strikes (x) are silent.")
                if (
                    re.search(r"[hHpP~/\\]", cell)
                    and "Slides, legato and vibrato use straight notes." not in warnings
                ):
                    warnings.append("Slides, legato and vibrato use straight notes.")
                for token in re.finditer(r"[0-9]+", cell):
                    fret = int(token.group())
                    midi = key + tab.capo + fret
                    if len(token.group()) > 2 or fret > 24 or midi > 127:
                        raise ToolError(
                            f"Check the fret in bar {bar}, string {string}. Use 0–24 and stay within MIDI range."
                        )
                    beat = 1 + token.start() * 4 / len(cell)
                    events.append((bar, beat, string, fret, midi))
        bars += len(widths)
        if tab.start_bar + bars - 1 > 16000 or bars > 64 or len(events) > 1000:
            raise ToolError("Use at most 64 bars and 1,000 notes ending by bar 16,000.")
    if not events:
        raise ToolError(
            "No pitched frets found. Include a digit, using 0 for an open string."
        )
    notes, fingering, previous = [], [], {}
    for bar, beat, string, fret, midi in sorted(events):
        at = (bar - 1) * 4 + beat
        if string in previous:
            earlier, when = previous[string]
            earlier["length"] = round(min(earlier["length"], at - when), 6)
        note = {
            "bar": bar,
            "beat": round(beat, 6),
            "note": f"{PITCHES[midi % 12]}{midi // 12 - 1}",
            "length": tab.length,
            "velocity": tab.velocity,
        }
        notes.append(note)
        previous[string] = note, at
        fingering.append({"string": string, "fret": fret, "midi": midi})
    return Transcription(
        tuning=list(tuning),
        bars=bars,
        notes=notes,
        fingering=fingering,
        warnings=warnings,
    )
