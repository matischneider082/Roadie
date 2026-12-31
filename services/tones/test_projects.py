"""Integration tests use an isolated library and the same Rust binary as the image."""

import base64
import json
import os
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from unittest.mock import patch

from fastmcp import Client
from fastmcp.exceptions import ToolError

from storage import Library
from tabs import Tab, parse_tab

RIFF = """e|0---3---|--------|
B|1---0---|--------|
G|0---0---|--------|
D|--------|----2---|
A|--------|0-------|
E|--------|--------|"""


class Tablature(unittest.TestCase):
    def test_guitar(self):
        parsed = parse_tab(Tab(text=RIFF))
        self.assertEqual(parsed.bars, 2)
        self.assertEqual(
            [p["midi"] for p in parsed.fingering], [64, 60, 55, 67, 59, 55, 45, 52]
        )
        self.assertEqual([n["beat"] for n in parsed.notes], [1, 1, 1, 3, 3, 3, 1, 3])
        self.assertEqual(parsed.notes[-1]["bar"], 2)
        self.assertEqual(parsed.notes[-1]["note"], "E3")
        self.assertEqual(parsed.fingering[-1]["string"], 4)

    def test_bass_drop_tuning_and_techniques(self):
        lines = "G|--------|\nD|--------|\nA|-------x|\nD|10h12~--|"
        parsed = parse_tab(
            Tab(
                text=lines + "\n\n" + lines,
                tuning=[43, 38, 33, 26],
                capo=1,
                start_bar=3,
                length=3,
            )
        )
        self.assertEqual([f["midi"] for f in parsed.fingering], [37, 39, 37, 39])
        self.assertEqual(parsed.notes[0]["length"], 1.5)
        self.assertEqual(parsed.notes[-1]["bar"], 4)
        self.assertEqual(len(parsed.warnings), 3)
        with self.assertRaisesRegex(ToolError, "tuning"):
            parse_tab(Tab(text=lines))

    def test_refuse_ambiguous_input(self):
        for tab in [
            "",
            "https://example.org/tab",
            RIFF.replace("0---3", "0--3"),
            RIFF.replace("3-", "25"),
            RIFF.replace("3-", "3b"),
            RIFF.replace("0---3", "0-|-3"),
        ]:
            with self.subTest(tab=tab), self.assertRaises((ToolError, ValueError)):
                parse_tab(Tab(text=tab))


class Revisions(unittest.TestCase):
    def test_persistence_and_concurrent_writes(self):
        with tempfile.TemporaryDirectory() as tmp:
            lib = Library(Path(tmp))
            pid = lib.create({"name": "A"})

            def attempt(i):
                try:
                    lib.save(pid, 1, {"name": "A", "marker": i})
                    return True
                except ToolError:
                    return False

            with ThreadPoolExecutor(2) as pool:
                self.assertEqual(sum(pool.map(attempt, [1, 2])), 1)
            reopened = Library(Path(tmp))
            self.assertEqual(reopened.get(pid)[0], 2)
            with self.assertRaises(ToolError):
                lib.undo(pid, 1)
            self.assertEqual(reopened.undo(pid, 2), {"name": "A"})
            self.assertEqual(lib.get(pid)[0], 3)
            with self.assertRaises(ToolError):
                lib.undo(pid, 3)

    def test_links_expire_and_are_bound_to_exact_revision(self):
        with tempfile.TemporaryDirectory() as tmp:
            lib = Library(Path(tmp))
            pid = lib.create({"name": "A"})
            with patch("storage.time.time", return_value=1):
                expired = lib.link(pid, 1)
            self.assertIsNone(lib.redeem(expired.encode()))
            code = lib.link(pid, 1)
            self.assertEqual(json.loads(lib.redeem(code.encode())), {"name": "A"})
            self.assertIsNone(lib.redeem(code.encode()))
            old = lib.link(pid, 1)
            lib.save(pid, 1, {"name": "A", "marker": 2})
            self.assertIsNone(lib.redeem(old.encode()))


class Workflow(unittest.IsolatedAsyncioTestCase):
    # Keep the import origin and library independent of any local server configuration.
    async def test_arrange(self):
        with (
            tempfile.TemporaryDirectory() as tmp,
            patch.dict(os.environ, ROADIE_DATA=tmp, ROADIE_PUBLIC_URL="", PORT="9123"),
        ):
            import projects

            with patch.object(projects, "library", Library(Path(tmp))):
                async with Client(projects.projects) as client:
                    await self.arrange(client)

    # Run a complete arrangement through MCP so the tests exercise the public contract.
    async def arrange(self, client):
        # Read structured results so every successful tool call checks the wire format.
        async def call(tool, **args):
            return (await client.call_tool(tool, args)).structured_content

        # Expect a tool error so refusals cannot pass as successful changes.
        async def reject(tool, **args):
            result = await client.call_tool(tool, args, raise_on_error=False)
            self.assertTrue(result.is_error, tool)
            return result.content[0].text

        state = await call("create_project", name="Evening", bpm=105)
        pid = state["project"]
        self.assertEqual(state["tracks"], [])
        self.assertEqual((await call("list_projects"))["projects"][0]["project"], pid)
        await reject(
            "create_track",
            project=pid,
            revision=1,
            name="Invalid",
            sound="../not-a-file",
        )
        await reject(
            "create_track",
            project=pid,
            revision=1,
            name="Invalid",
            sound="soft-electric",
            tab={"text": RIFF},
            notes=[{"bar": 1, "beat": 1, "note": "A3"}],
        )
        state = await call(
            "create_track",
            project=pid,
            revision=1,
            name="Picked",
            sound="soft-electric",
            tab={"text": RIFF},
        )
        guitar = state["tracks"][0]["track"]
        self.assertEqual(state["tracks"][0]["notes"], 8)
        self.assertIn(
            "get_project",
            await reject(
                "edit_track", project=pid, revision=1, track=guitar, mute=True
            ),
        )
        await reject(
            "edit_track",
            project=pid,
            revision=2,
            track=guitar,
            change={"macros": {"tone": 200}},
        )
        await reject(
            "edit_track",
            project=pid,
            revision=2,
            track=guitar,
            change={"shape": {"badField": 9}},
            mute=True,
        )
        await reject("edit_track", project=pid, revision=2, track=999, mute=True)
        self.assertEqual((await call("get_project", project=pid))["revision"], 2)
        before = await client.call_tool("preview_project", {"project": pid})
        self.assertTrue(base64.b64decode(before.content[0].data).startswith(b"RIFF"))
        state = await call(
            "edit_track",
            project=pid,
            revision=2,
            track=guitar,
            volume=67,
            pan=-23,
            change={"macros": {"tone": 24, "echo": 0}, "shape": {"width": 15}},
        )
        self.assertEqual(state["tracks"][0]["pan"], -23)
        self.assertEqual(state["tracks"][0]["volume"], 67)
        read = await call("read_track", project=pid, track=guitar)
        self.assertEqual(read["settings"]["macros"]["tone"], 24)
        self.assertEqual(read["settings"]["shape"]["width"], 15)
        note = read["bars"][0]["notes"][0][0]
        after = await client.call_tool("preview_project", {"project": pid})
        self.assertNotEqual(after.content[0].data, before.content[0].data)
        await reject("preview_project", project=pid, start=3)
        await call(
            "edit_track_notes",
            project=pid,
            revision=3,
            track=guitar,
            changes=[{"id": note, "velocity": 93}],
        )
        read = await call("read_track", project=pid, track=guitar)
        self.assertEqual(read["bars"][0]["notes"][0][-1], 93)
        state = await call(
            "create_track",
            project=pid,
            revision=4,
            name="Bass",
            sound="song-001-1",
            notes=[{"bar": 1, "beat": 1, "note": "C3", "length": 1.5}],
        )
        self.assertEqual(len(state["tracks"]), 2)
        song = (await call("export_project", project=pid))["file"]
        self.assertEqual(song["tracks"][0]["regions"][0]["notes"][0]["string"], 3)
        self.assertEqual(song["tracks"][1]["regions"][0]["notes"][0]["len"], 1440)
        midi = (await call("export_project", project=pid, format="midi"))["base64"]
        self.assertTrue(base64.b64decode(midi).startswith(b"MThd"))
        # Check that a single-sound export preserves the earlier macro edit.
        sound = (
            await call("export_project", project=pid, format="sound", track=guitar)
        )["file"]
        self.assertAlmostEqual(sound["sounds"][0]["macros"][0], 0.24)
        state = await call(
            "create_track", project=pid, revision=5, name="Lead", sound="mellow-lead"
        )
        audition = await client.call_tool(
            "preview_project", {"project": pid, "track": state["tracks"][-1]["track"]}
        )
        self.assertTrue(base64.b64decode(audition.content[0].data).startswith(b"RIFF"))
        restored = await call("undo_project_edit", project=pid, revision=6)
        self.assertEqual(restored["revision"], 7)
        self.assertEqual(len(restored["tracks"]), 2)
        self.assertFalse(restored["can_undo"])
        await reject("undo_project_edit", project=pid, revision=7)
        slower = await call("set_project_tempo", project=pid, revision=7, bpm=72)
        self.assertEqual(slower["bpm"], 72)
        self.assertEqual(
            (await call("export_project", project=pid))["file"]["tracks"],
            song["tracks"],
        )
        # An MCP client needs a complete link even when it has no browser origin.
        with patch("projects.PORT", 0):
            self.assertIn(
                "ROADIE_PUBLIC_URL",
                await reject("open_in_roadie", project=pid, revision=8),
            )
        with patch("projects.ORIGIN", "https://music.example:9443"):
            remote = await call("open_in_roadie", project=pid, revision=8)
            self.assertTrue(
                remote["url"].startswith("https://music.example:9443/app/#project=")
            )
        link = await call("open_in_roadie", project=pid, revision=8)
        self.assertTrue(link["url"].startswith("http://127.0.0.1:9123/app/#project="))
        code = link["url"].split("#project=")[1]
        from starlette.requests import Request

        from projects import redeem

        request = Request(
            {"type": "http", "headers": [(b"x-roadie-import", code.encode())]}
        )
        response = await redeem(request)
        self.assertEqual(response.status_code, 200)
        self.assertEqual(response.headers["cache-control"], "no-store")
        self.assertEqual(json.loads(response.body)["tempo"], 72)
        self.assertEqual((await redeem(request)).status_code, 404)


if __name__ == "__main__":
    unittest.main()
