import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

os.environ["STUDIO_ORIGIN"] = "https://studio.example"
os.environ["MONTHLY_ACTIONS"] = "3"
os.environ["DAILY_ACTIONS"] = "2"
from fastapi.testclient import TestClient
from starlette.websockets import WebSocketDisconnect

import app
import assistant_api as ai


class Room(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        app.db_path = tmp.name + "/usage.db"
        ai.KEYS = Path(tmp.name)
        self.client = TestClient(
            app.app, headers={"x-auth-request-user": "u", "origin": app.origin}
        )
        self.addCleanup(self.client.close)

    def test_auth(self):
        self.assertEqual(TestClient(app.app).get("/room/options").status_code, 401)
        self.assertEqual(
            self.client.post(
                "/room/ai/chat", headers={"origin": "https://elsewhere.test"}
            ).status_code,
            403,
        )
        self.assertEqual(self.client.get("/room/options").json()["providers"], [])
        self.assertEqual(
            self.client.post("/room/ai/listen", content=b"x").status_code, 503
        )
        self.assertEqual(
            self.client.post("/room/ai/chat", content=b"x" * 20001).status_code, 413
        )
        self.assertEqual(self.client.get("/room/").status_code, 200)

    def test_quota(self):
        with (
            patch.object(ai, "providers", return_value=["openai"]),
            patch.object(ai, "coach", return_value={"action": "test"}),
        ):
            url = "/room/ai/chat"
            data = dict(provider="openai", role="Producer", text="Listen")
            self.assertEqual(
                self.client.post(url, json=dict(data, role="bad")).status_code, 422
            )
            for user, code in [
                ("a", 200),
                ("a", 200),
                ("a", 429),
                ("b", 200),
                ("c", 429),
            ]:
                self.assertEqual(
                    self.client.post(
                        url, json=data, headers={"x-auth-request-user": user}
                    ).status_code,
                    code,
                )
            with patch.dict(os.environ, {"MONTHLY_ACTIONS": "0"}):
                self.assertEqual(self.client.post(url, json=data).status_code, 429)

    def test_voice(self):
        (ai.KEYS / "openai").write_text("fake")
        with (
            patch.object(ai, "transcribe", return_value="test"),
            patch.object(ai, "speak", return_value=b"mp3"),
        ):
            self.assertEqual(
                self.client.post(
                    "/room/ai/listen",
                    content=b"x",
                    headers={"Content-Type": "audio/webm"},
                ).json()["text"],
                "test",
            )
            self.assertEqual(
                self.client.post("/room/ai/speak", content="test").content, b"mp3"
            )
        self.assertNotIn("fake", self.client.get("/room/options").text)

    def test_pair(self):
        path = "/room/connect/" + "a" * 32
        with self.assertRaises(WebSocketDisconnect):
            with self.client.websocket_connect(
                path, headers={"origin": "https://elsewhere.test"}
            ):
                pass
        with (
            self.client.websocket_connect(path) as a,
            self.client.websocket_connect(path) as b,
        ):
            self.assertEqual(a.receive_json(), dict(type="start"))
            with self.assertRaises(WebSocketDisconnect):
                with self.client.websocket_connect(path):
                    pass
            for message in [
                dict(type="chat", text="Take 2"),
                dict(type="offer", sdp="test"),
            ]:
                a.send_json(message)
                self.assertEqual(b.receive_json(), message)
        self.assertFalse(app.rooms)

    def test_structure(self):
        with self.assertRaises(ValueError):
            ai.Advice(action="yes")
        with self.assertRaises(ValueError):
            ai.Question(provider="unknown", role="Producer", text="x")
        self.assertEqual(len(ai.ROLES), 6)


class Secrets(unittest.TestCase):
    def test_rotation(self):
        from contextlib import redirect_stdout
        from io import StringIO

        from setup_keys import provision

        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp) / "secret"
            output = StringIO()
            values = iter(["", "fake-one", "", "", "", "", "fake-two", "", "", ""])
            with redirect_stdout(output):
                for _ in range(2):
                    provision(directory, lambda prompt: next(values), os.getgid())
            self.assertNotIn("fake", output.getvalue())
            self.assertEqual((directory / "openai").read_text(), "fake-two")
            self.assertEqual((directory / "openai").stat().st_mode & 0o777, 0o440)
            self.assertEqual(len(list(directory.iterdir())), 1)


class Coaching(unittest.TestCase):
    # Keep the Anthropic fixture on its expected host even with a local SDK proxy.
    @patch.dict(os.environ, ANTHROPIC_BASE_URL="https://api.anthropic.com")
    def test_adapters_with_fake_transport(self):
        from contextlib import ExitStack

        import httpx

        advice = {
            "action": "Match levels",
            "listen_for": "Vocal masking",
            "check": "Compare in mono",
        }

        # Return provider-shaped tool calls without sending a network request.
        def fake(_client, request, **kwargs):
            data = json.loads(request.content)
            self.assertIn("tools", data)
            if request.url.host == "api.anthropic.com":
                tool = {
                    "id": "id",
                    "type": "tool_use",
                    "name": "Advice",
                    "input": advice,
                }
                body = dict(
                    id="msg",
                    type="message",
                    role="assistant",
                    content=[tool],
                    model="test",
                    stop_reason="tool_use",
                    usage=dict(input_tokens=11, output_tokens=12),
                )
            else:
                tool = {
                    "id": "id",
                    "type": "function",
                    "function": {"name": "Advice", "arguments": json.dumps(advice)},
                }
                message = dict(role="assistant", content=None, tool_calls=[tool])
                body = dict(
                    id="chat",
                    object="chat.completion",
                    created=1,
                    model="test",
                    choices=[
                        dict(index=0, finish_reason="tool_calls", message=message)
                    ],
                )
            import sys

            client = sys.modules[request.__class__.__module__.split(".")[0]]
            return client.Response(200, json=body, request=request)

        with ExitStack() as stack:
            stack.enter_context(patch.object(ai, "key", return_value="fake"))
            stack.enter_context(patch.object(ai, "model", return_value="test"))
            stack.enter_context(patch.object(httpx.Client, "send", fake))
            try:
                import httpx2
            except ImportError:
                pass
            else:
                stack.enter_context(patch.object(httpx2.Client, "send", fake))
            for p in ("anthropic", "openai", "google", "xai"):
                with self.subTest(p=p):
                    result = ai.coach(
                        ai.Question(provider=p, role="Producer", text="Vocals?")
                    )
                    self.assertEqual(result.model_dump(), advice)

    # Verify default and overridden STT_MODEL/TTS_MODEL payloads with a fake httpx transport.
    def test_speech_models_with_fake_transport(self):
        import httpx

        seen = []

        def fake(_client, request, **kwargs):
            seen.append((request.url.path, request.read()))
            if request.url.path.endswith("/audio/transcriptions"):
                return httpx.Response(200, json={"text": "hello"}, request=request)
            return httpx.Response(200, content=b"mp3-bytes", request=request)

        with (
            patch.object(ai, "key", return_value="fake"),
            patch.object(httpx.Client, "send", fake),
        ):
            with patch.dict(os.environ, {}, clear=False):
                os.environ.pop("STT_MODEL", None)
                os.environ.pop("TTS_MODEL", None)
                self.assertEqual(ai.transcribe(b"audio", "webm"), "hello")
                self.assertEqual(ai.speak("Play softer"), b"mp3-bytes")
            self.assertIn(b"gpt-transcribe", seen[0][1])
            self.assertIn(b"gpt-4o-mini-tts", seen[1][1])
            with patch.dict(os.environ, {"STT_MODEL": "custom-stt"}):
                self.assertEqual(ai.transcribe(b"audio", "webm"), "hello")
            self.assertIn(b"custom-stt", seen[2][1])
