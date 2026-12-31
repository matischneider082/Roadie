"""Run bounded, stateless Rust operations. Only the instrument directory reaches the worker."""

import json
import os
import shutil
import subprocess
from pathlib import Path
from threading import BoundedSemaphore

from fastmcp.exceptions import ToolError

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
ENGINE = (
    os.getenv("ROADIE_ENGINE")
    or shutil.which("roadie-tones")
    or str(ROOT / "target/release/roadie-tones")
)
PACKS = Path(os.getenv("ROADIE_INSTRUMENTS", ROOT / "assets/instruments"))
REVISION = os.getenv("ROADIE_REVISION", "development")
SLOTS = BoundedSemaphore(2)

READ = {
    "readOnlyHint": True,
    "destructiveHint": False,
    "idempotentHint": True,
    "openWorldHint": False,
}
ADD = {
    "readOnlyHint": False,
    "destructiveHint": False,
    "idempotentHint": False,
    "openWorldHint": False,
}
EDIT = {
    "readOnlyHint": False,
    "destructiveHint": True,
    "idempotentHint": False,
    "openWorldHint": False,
}


def engine(*args: str, payload: bytes = b"") -> bytes:
    try:
        with SLOTS:
            return subprocess.run(
                [ENGINE, *args],
                input=payload,
                capture_output=True,
                env={"ROADIE_INSTRUMENTS": str(PACKS)},
                timeout=20,
                check=True,
            ).stdout
    except (OSError, subprocess.SubprocessError) as exc:
        raise ToolError(
            "Roadie's Rust audio worker could not complete this request."
        ) from exc


def studio(op: str, project: dict | None = None, **fields):
    body = json.dumps(dict(op=op, project=project, **fields), allow_nan=False).encode()
    if len(body) > 7 << 20:
        raise ToolError("The arrangement is too large. Split it into smaller projects.")
    output = engine("studio", payload=body)
    if output.startswith((b"RIFF", b"MThd")):
        return output
    result = json.loads(output)
    if "error" in result:
        raise ToolError(result["error"][:500])
    return result
