import asyncio
import base64
import hashlib
import hmac
import logging
import os
import secrets
import sqlite3
import time
from contextlib import closing
from datetime import UTC, datetime
from urllib.parse import urlsplit

from fastapi import (
    FastAPI,
    HTTPException,
    Request,
    Response,
    WebSocket,
    WebSocketDisconnect,
)
from fastapi.concurrency import run_in_threadpool
from fastapi.staticfiles import StaticFiles
from pydantic import ValidationError

import assistant_api as ai

app = FastAPI(docs_url=None, redoc_url=None, openapi_url=None)
origin = os.environ["STUDIO_ORIGIN"]
if not origin.startswith("https://") or urlsplit(origin).netloc != origin[8:]:
    raise ValueError("Expected HTTPS origin")
db_path = os.getenv("USAGE_DB", "/data/usage.db")
rooms = {}
slots = asyncio.Semaphore(3)
for name in ("instructor", "httpx", "openai", "anthropic"):
    logging.getLogger(name).setLevel(logging.CRITICAL)


# Count both quotas in one transaction so a rejected request spends neither.
def reserve(user):
    # Reserve before network access. A failed attempt counts too.
    now = datetime.now(UTC)
    limits = [
        ("all", now.strftime("%Y-%m"), int(os.getenv("MONTHLY_ACTIONS", "0"))),
        (
            "user:" + hashlib.sha256(user.encode()).hexdigest(),
            now.date().isoformat(),
            int(os.getenv("DAILY_ACTIONS", "0")),
        ),
    ]
    # SQLite's transaction context commits or rolls back but leaves the file open.
    with closing(sqlite3.connect(db_path)) as db, db:
        db.execute(
            "CREATE TABLE IF NOT EXISTS usage (owner TEXT, period TEXT, n INTEGER, PRIMARY KEY(owner,period))"
        )
        db.execute("BEGIN IMMEDIATE")
        db.execute("DELETE FROM usage WHERE period < ?", (now.strftime("%Y-%m"),))
        for owner, period, limit in limits:
            if limit <= 0:
                raise HTTPException(429)
            row = db.execute(
                "INSERT INTO usage VALUES (?,?,1) ON CONFLICT(owner,period) DO UPDATE SET n=n+1 WHERE n<? RETURNING n",
                (owner, period, limit),
            ).fetchone()
            if not row:
                raise HTTPException(429)


def enabled():
    return all(int(os.getenv(k, "0")) > 0 for k in ("MONTHLY_ACTIONS", "DAILY_ACTIONS"))


@app.middleware("http")
async def private(request, call_next):
    if not request.headers.get("x-auth-request-user"):
        return Response(status_code=401)
    if request.method != "GET" and request.headers.get("origin") != origin:
        return Response(status_code=403)
    response = await call_next(request)
    response.headers["Cache-Control"] = "no-store"
    return response


@app.get("/room/options")
def options():
    ice = []
    turn = os.getenv("TURN_URL", "")
    if turn.startswith(("turn:", "turns:")) and ai.key("turn"):
        username = str(int(time.time()) + 3600) + ":" + secrets.token_hex(8)
        # Standard coturn time-limited REST credentials.
        credential = base64.b64encode(
            hmac.digest(ai.key("turn").encode(), username.encode(), "sha1")
        ).decode()
        ice.append(dict(urls=turn, username=username, credential=credential))
    return dict(
        roles=list(ai.ROLES),
        providers=ai.providers() if enabled() else [],
        voice=enabled() and bool(ai.key("openai")),
        ice=ice,
    )


@app.post("/room/ai/{task}")
async def assist(task: str, request: Request):
    if task not in ("chat", "listen", "speak"):
        raise HTTPException(404)
    data = bytearray()
    async for chunk in request.stream():
        if len(data) + len(chunk) > (2_000_000 if task == "listen" else 20000):
            raise HTTPException(413)
        data.extend(chunk)
    if not data:
        raise HTTPException(400)
    mime = request.headers.get("content-type", "").split(";")[0]
    if task == "chat":
        try:
            q = ai.Question.model_validate_json(bytes(data))
        except ValidationError:
            raise HTTPException(422) from None
        if q.role not in ai.ROLES or q.provider not in ai.providers():
            raise HTTPException(422)
        work, args = ai.coach, (q,)
    else:
        if not ai.key("openai"):
            raise HTTPException(503)
        if task == "listen":
            ext = {"audio/webm": "webm", "audio/mp4": "mp4", "audio/wav": "wav"}.get(
                mime
            )
            if not ext:
                raise HTTPException(415)
            work, args = ai.transcribe, (bytes(data), ext)
        else:
            if len(data) > 4200:
                raise HTTPException(413)
            work, args = ai.speak, (data.decode(errors="replace")[:1200],)
    if slots.locked():
        raise HTTPException(429)
    async with slots:
        reserve(request.headers["x-auth-request-user"])
        try:
            result = await run_in_threadpool(work, *args)
        except Exception:
            raise HTTPException(502, "Provider unavailable") from None
    if task == "speak":
        return Response(result, media_type="audio/mpeg")
    return result if task == "chat" else {"text": result}


@app.websocket("/room/connect/{code}")
async def connect(ws: WebSocket, code: str):
    import re

    if (
        not ws.headers.get("x-auth-request-user")
        or ws.headers.get("origin") != origin
        or not re.fullmatch("[a-f0-9]{32}", code)
    ):
        return await ws.close(code=1008)
    if len(rooms) >= 64 and code not in rooms:
        return await ws.close(code=1013)
    group = rooms.setdefault(code, [])
    if len(group) >= 2:
        return await ws.close(code=1008)
    starts_pair = len(group) == 1
    group.append(ws)
    try:
        await ws.accept()
        if starts_pair:
            await group[0].send_json({"type": "start"})
        async with asyncio.timeout(3600):
            start, count = time.monotonic(), 0
            while True:
                msg = await ws.receive_json()
                if time.monotonic() - start > 10:
                    start, count = time.monotonic(), 0
                count += 1
                if (
                    count > 90
                    or not isinstance(msg, dict)
                    or msg.get("type") not in ("chat", "offer", "answer", "ice")
                ):
                    return await ws.close(code=1008)
                if msg["type"] == "chat" and (
                    not isinstance(msg.get("text"), str) or len(msg["text"]) > 1600
                ):
                    return await ws.close(code=1008)
                for peer in tuple(group):
                    if peer is not ws:
                        await peer.send_json(msg)
    except (WebSocketDisconnect, ValueError, TimeoutError, RuntimeError):
        pass
    finally:
        if rooms.get(code) is group:
            rooms.pop(code, None)
        for peer in tuple(group):
            try:
                await peer.close()
            except (RuntimeError, WebSocketDisconnect):
                pass


app.mount("/room", StaticFiles(directory="static", html=True))
