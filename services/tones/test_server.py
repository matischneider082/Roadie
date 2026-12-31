"""Exercise the deployed image or a locally started server, including the real MCP handshake."""

import asyncio
import base64
import json
import os
import unittest
import wave
from io import BytesIO
from pathlib import Path

import httpx2 as httpx
from fastmcp import Client
from websockets.asyncio.client import connect
from websockets.exceptions import InvalidStatus

URL = os.environ.get("ROADIE_URL", "http://127.0.0.1:8765").rstrip("/")


class ServerTests(unittest.IsolatedAsyncioTestCase):
    def test_player(self):
        health = httpx.get(f"{URL}/healthz").raise_for_status().json()
        self.assertGreaterEqual(health["songs"], 398)
        self.assertGreaterEqual(health["tones"], 1011)
        page = httpx.get(f"{URL}/app/").raise_for_status()
        self.assertIn("Roadie", page.text)
        self.assertEqual(page.headers["cross-origin-embedder-policy"], "require-corp")
        self.assertEqual(page.headers["cross-origin-opener-policy"], "same-origin")
        self.assertEqual(httpx.get(f"{URL}/app/roadie.wasm").content[:4], b"\x00asm")
        sample = httpx.head(f"{URL}/app/instruments/electric-guitar.rhpack")
        self.assertEqual(sample.status_code, 200)
        self.assertEqual(
            httpx.get(f"{URL}/app/instruments/unknown.rhpack").status_code, 404
        )

    async def test_live_routing(self):
        """Only answer requests to our disposable tab. Never inspect other players' songs."""
        endpoint = URL.replace("http", "ws", 1) + "/live"
        token = Path(os.environ["ROADIE_TOKEN_FILE"]).read_text().strip()
        for origin in [None, "https://unrelated.invalid"]:
            with self.assertRaises(InvalidStatus):
                async with connect(endpoint, origin=origin):
                    self.fail("Unexpected WebSocket origin accepted")
        async with (
            Client(URL + "/mcp", auth=token, timeout=20) as client,
            connect(endpoint, origin=URL) as one,
            connect(endpoint, origin=URL) as two,
        ):
            project = json.loads(await one.recv())["project"]
            other = json.loads(await two.recv())["project"]
            self.assertNotEqual(project, other)
            listed = await client.call_tool("list_web_sessions", {})
            self.assertIn(
                {"project": project, "code": project[-6:]},
                listed.structured_content["sessions"],
            )
            request = asyncio.create_task(
                client.call_tool("get_project", {"project": project})
            )
            command = json.loads(await asyncio.wait_for(one.recv(), 5))
            self.assertEqual(command["op"], "get")
            # Even with a known call id the other tab cannot answer it.
            await two.send(json.dumps({"id": command["id"], "error": "Wrong tab"}))
            await one.send(json.dumps({"id": "stale", "error": "Stale reply"}))
            overlap = await client.call_tool(
                "get_project", {"project": project}, raise_on_error=False
            )
            self.assertTrue(overlap.is_error)
            await one.send(
                json.dumps(
                    {
                        "id": command["id"],
                        "data": {
                            "project": other,
                            "revision": 7,
                            "name": "In the browser",
                            "bpm": 99,
                            "tracks": [],
                            "can_undo": False,
                            "warnings": [],
                            "live": {
                                "armed": None,
                                "transport": "stopped",
                                "audio": "off",
                                "tick": 0,
                                "meter": "4/4",
                                "demo": False,
                            },
                        },
                    }
                )
            )
            result = (await request).structured_content
            self.assertEqual(result["project"], project)
            self.assertEqual(result["revision"], 7)
            request = asyncio.create_task(
                client.call_tool(
                    "set_project_tempo",
                    {
                        "project": project,
                        "revision": 7,
                        "bpm": 104,
                    },
                    raise_on_error=False,
                )
            )
            command = json.loads(await asyncio.wait_for(one.recv(), 5))
            self.assertEqual(
                (command["op"], command["revision"], command["bpm"]), ("tempo", 7, 104)
            )
            await one.close()
            self.assertTrue((await request).is_error)
            stale = await client.call_tool(
                "get_project", {"project": project}, raise_on_error=False
            )
            self.assertTrue(stale.is_error)

    async def test_tools(self):
        endpoint = f"{URL}/mcp"
        token = Path(os.environ["ROADIE_TOKEN_FILE"]).read_text().strip()
        for headers in [{}, {"Authorization": "Bearer pretend-invalid"}]:
            self.assertEqual(
                httpx.post(endpoint, headers=headers, json={}).status_code, 401
            )
        async with Client(endpoint, auth=token, timeout=40) as client:
            schema = {t.name: t for t in await client.list_tools()}
            tools = set(schema)
            for name in (
                "search_songs",
                "search_presets",
                "list_web_sessions",
                "read_tab",
                "read_track",
                "preview_project",
                "export_project",
            ):
                self.assertTrue(schema[name].annotations.read_only_hint)
                self.assertFalse(schema[name].annotations.open_world_hint)
            for name in (
                "web_transport",
                "create_project",
                "create_track",
                "edit_track",
                "set_project_tempo",
                "edit_track_notes",
                "open_in_roadie",
                "undo_project_edit",
            ):
                self.assertFalse(schema[name].annotations.read_only_hint)
            self.assertTrue(schema["edit_track"].annotations.destructive_hint)
            self.assertTrue(schema["create_track"].output_schema)
            self.assertIn("revision", schema["edit_track"].input_schema["required"])
            prompts = {p.name for p in await client.list_prompts()}
            self.assertTrue({"arrange_tab", "shape_track"} <= prompts)
            self.assertIn(
                "read_tab",
                (await client.get_prompt("arrange_tab")).messages[0].content.text,
            )
            guide = await client.read_resource("roadie://guide/workflows")
            self.assertIn("create_track", guide[0].text)
            tab = await client.call_tool(
                "read_tab", {"tab": {"text": "G|----|\nD|----|\nA|----|\nE|0-3-|"}}
            )
            self.assertEqual(
                [n["note"] for n in tab.structured_content["notes"]], ["E1", "G1"]
            )
            presets = await client.call_tool(
                "search_presets", {"query": "soft electric"}
            )
            self.assertIn("soft-electric", [p["id"] for p in presets.data["presets"]])
            self.assertEqual(httpx.post(f"{URL}/project-import").status_code, 404)
            self.assertTrue(
                {
                    "search_songs",
                    "get_song_tone",
                    "export_song_tone",
                    "preview_song_tone",
                }
                <= tools
            )
            if httpx.get(f"{URL}/healthz").json()["relay"]:
                self.assertTrue({"get_studio", "choose_sound", "set_macro"} <= tools)
            found = await client.call_tool(
                "search_songs", {"query": "Every breath police"}
            )
            part = found.data["songs"][0]["parts"][0]
            tone = part["tone"]
            self.assertEqual(part["preset"], "soft-electric")
            info = (await client.call_tool("get_song_tone", {"tone": tone})).data
            self.assertIn("seconds", info["reference"])
            self.assertEqual(info["settings"]["macros"]["sustain"], 37)
            file = (await client.call_tool("export_song_tone", {"tone": tone})).data
            self.assertEqual(file["version"], 1)
            (patch,) = file["sounds"]
            self.assertAlmostEqual(patch["shape"]["width"], 0.72)
            wrong = await client.call_tool(
                "get_song_tone", {"tone": "song-000-7"}, raise_on_error=False
            )
            self.assertTrue(wrong.is_error)
            wavs = []
            for version in ("base", "tuned"):
                result = await client.call_tool(
                    "preview_song_tone", {"tone": tone, "version": version}
                )
                raw = base64.b64decode(result.content[0].data)
                with wave.open(BytesIO(raw)) as audio:
                    self.assertEqual(
                        (audio.getframerate(), audio.getnchannels()), (32000, 2)
                    )
                    self.assertGreater(audio.getnframes(), 150000)
                wavs.append(raw)
            self.assertNotEqual(*wavs)
            catalog = []
            for offset in range(0, 400, 25):
                catalog.extend(
                    (
                        await client.call_tool(
                            "search_songs", {"offset": offset, "limit": 25}
                        )
                    ).data["songs"]
                )
            self.assertEqual(len(catalog), httpx.get(f"{URL}/healthz").json()["songs"])
            self.assertEqual(
                len({p["tone"] for s in catalog for p in s["parts"]}),
                httpx.get(f"{URL}/healthz").json()["tones"],
            )


if __name__ == "__main__":
    unittest.main()
