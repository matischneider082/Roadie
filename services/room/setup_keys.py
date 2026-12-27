"""Run directly on the Linux host in a private administrative terminal."""

import getpass
import os
import sys
import tempfile
import warnings
from pathlib import Path


def provision(directory, ask=getpass.getpass, gid=10001):
    os.umask(0o077)
    directory.mkdir(mode=0o700, parents=True, exist_ok=True)
    if directory.is_symlink() or directory.stat().st_uid != os.geteuid():
        raise PermissionError("Expected a private directory owned by the operator")
    os.chown(directory, -1, gid)
    directory.chmod(0o750)
    for provider in ["anthropic", "openai", "google", "xai", "turn"]:
        value = ask(
            provider + " secret (hidden, Enter keeps current or skips): "
        ).strip()
        if not value:
            continue
        if any(c.isspace() for c in value) or not value.isascii():
            raise ValueError("Unexpected characters, check the pasted value")
        with tempfile.NamedTemporaryFile(dir=directory, delete=False) as f:
            try:
                f.write(value.encode())
                f.flush()
                os.fsync(f.fileno())
                os.fchown(f.fileno(), -1, gid)
                os.fchmod(f.fileno(), 0o440)
                os.replace(f.name, directory / provider)
            finally:
                Path(f.name).unlink(missing_ok=True)
        print(provider + " installed")


if __name__ == "__main__":
    if not (sys.stdin.isatty() and sys.stderr.isatty() and os.geteuid() == 0):
        sys.exit(
            "Run with sudo in a private interactive terminal on the target Linux server."
        )
    warnings.simplefilter("error", getpass.GetPassWarning)
    provision(Path("/etc/roadie/room"))
