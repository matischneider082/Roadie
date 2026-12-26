"""One private library per operator. Writes compare revisions after rendering, inside SQLite."""

import hashlib
import json
import secrets
import sqlite3
import time
from contextlib import closing, contextmanager
from pathlib import Path

from fastmcp.exceptions import ToolError

STALE = (
    "Project changed. Call get_project and review the latest revision before retrying."
)
LINK_SECONDS = 900


class Library:
    def __init__(self, directory: Path):
        directory.mkdir(mode=0o700, parents=True, exist_ok=True)
        self.path = directory / "projects.sqlite3"
        with self.connection() as db:
            db.executescript("""
                CREATE TABLE IF NOT EXISTS projects (
                    id TEXT PRIMARY KEY, name TEXT NOT NULL, revision INTEGER NOT NULL,
                    document TEXT NOT NULL, previous TEXT, updated INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS links (
                    digest BLOB PRIMARY KEY, project TEXT NOT NULL,
                    revision INTEGER NOT NULL, expires INTEGER NOT NULL
                );
            """)

    @contextmanager
    def connection(self):
        with closing(sqlite3.connect(self.path, timeout=5)) as db, db:
            db.row_factory = sqlite3.Row
            yield db

    def list(self, offset, limit):
        with self.connection() as db:
            return [
                dict(r)
                for r in db.execute(
                    "SELECT id AS project,name,revision FROM projects ORDER BY updated DESC,id LIMIT ? OFFSET ?",
                    (limit, offset),
                )
            ]

    def get(self, project, revision=None):
        with self.connection() as db:
            row = db.execute(
                "SELECT revision,document,previous IS NOT NULL AS undo FROM projects WHERE id=?",
                (project,),
            ).fetchone()
        if row is None:
            raise ToolError("Unknown project. Call list_projects or create_project.")
        if revision is not None and revision != row["revision"]:
            raise ToolError(STALE)
        return row["revision"], json.loads(row["document"]), bool(row["undo"])

    def create(self, doc):
        project = secrets.token_hex(12)
        with self.connection() as db:
            db.execute(
                "INSERT INTO projects VALUES (?,?,1,?,NULL,?)",
                (project, doc["name"], json.dumps(doc), time.time_ns()),
            )
        return project

    def save(self, project, revision, doc):
        data = json.dumps(doc, separators=(",", ":"), allow_nan=False)
        if len(data) > 4 << 20:
            raise ToolError("This project would exceed 4 MiB. Use a smaller part.")
        with self.connection() as db:
            result = db.execute(
                """UPDATE projects SET previous=document,document=?,revision=revision+1,updated=?
                                   WHERE id=? AND revision=?""",
                (data, time.time_ns(), project, revision),
            )
            if not result.rowcount:
                raise ToolError(STALE)

    def undo(self, project, revision):
        with self.connection() as db:
            row = db.execute(
                """UPDATE projects SET document=previous,previous=NULL,revision=revision+1,updated=?
                                WHERE id=? AND revision=? AND previous IS NOT NULL RETURNING document""",
                (time.time_ns(), project, revision),
            ).fetchone()
            if row is None:
                raise ToolError(
                    "Nothing to undo at this revision. Read get_project first."
                )
            return json.loads(row["document"])

    def link(self, project, revision):
        code = secrets.token_urlsafe(32)
        now = int(time.time())
        with self.connection() as db:
            db.execute("DELETE FROM links WHERE expires<=?", (now,))
            row = db.execute(
                """INSERT INTO links SELECT ?,id,revision,? FROM projects
                                WHERE id=? AND revision=?""",
                (
                    hashlib.sha256(code.encode()).digest(),
                    now + LINK_SECONDS,
                    project,
                    revision,
                ),
            )
            if not row.rowcount:
                raise ToolError(STALE)
        return code

    def redeem(self, code: bytes):
        with self.connection() as db:
            link = db.execute(
                "DELETE FROM links WHERE digest=? AND expires>? RETURNING project,revision",
                (hashlib.sha256(code).digest(), int(time.time())),
            ).fetchone()
            if link:
                row = db.execute(
                    "SELECT document FROM projects WHERE id=? AND revision=?",
                    tuple(link),
                ).fetchone()
                if row:
                    return row["document"]
        return None
