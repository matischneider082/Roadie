"""One opt-in WebSocket per open song. Only authenticated MCP tools can issue calls."""

import asyncio
import json
import secrets
import time
from dataclasses import dataclass

from fastmcp.exceptions import ToolError
from starlette.websockets import WebSocket, WebSocketDisconnect

TIMEOUT = 15
MAX_BYTES = 512 * 1024
GONE = "The web session ended. Enable live MCP in Song and use list_web_sessions again."


@dataclass
class Tab:
    socket: WebSocket
    pending: asyncio.Future | None = None
    call_id: str | None = None


# One ASGI worker owns both MCP and the sockets. Never persist or resume a tab id.
tabs: dict[str, Tab] = {}


async def connect(socket: WebSocket, origin: str):
    expected = (
        origin
        or f"{'https' if socket.url.scheme == 'wss' else 'http'}://{socket.url.netloc}"
    )
    if socket.headers.getlist("origin") != [expected] or len(tabs) >= 32:
        await socket.close()
        return
    await socket.accept()
    project = "web-" + secrets.token_hex(12)
    tab = Tab(socket)
    try:
        await socket.send_json({"project": project, "now": time.time_ns() // 1_000_000})
        tabs[project] = tab
        while True:
            message = await socket.receive_json()
            if (
                not isinstance(message, dict)
                or tab.pending is None
                or tab.pending.done()
                or message.get("id") != tab.call_id
            ):
                continue
            tab.pending.set_result(message)
    except (WebSocketDisconnect, OSError):
        pass
    except (ValueError, KeyError, RecursionError, TypeError):
        await socket.close(code=1003)
    finally:
        tabs.pop(project, None)
        if tab.pending is not None and not tab.pending.done():
            tab.pending.set_exception(
                ToolError(GONE + " Verify the edit before retrying.")
            )


async def request(project: str, op: str, **args) -> dict:
    tab = tabs.get(project)
    if tab is None:
        raise ToolError(GONE)
    if tab.pending is not None:
        raise ToolError("Another call is in progress in this tab. Wait for its reply.")
    tab.call_id = secrets.token_hex(12)
    payload = json.dumps(
        {
            "id": tab.call_id,
            "expires": time.time_ns() // 1_000_000 + (TIMEOUT - 1) * 1000,
            "op": op,
            **args,
        },
        ensure_ascii=False,
        allow_nan=False,
    )
    if len(payload.encode()) > MAX_BYTES:
        raise ToolError("Split this edit into smaller changes.")
    tab.pending = asyncio.get_running_loop().create_future()
    try:
        async with asyncio.timeout(TIMEOUT):
            await tab.socket.send_text(payload)
            reply = await tab.pending
    except (TimeoutError, WebSocketDisconnect, OSError, RuntimeError) as exc:
        raise ToolError(
            "Web player did not confirm. Check get_project before retrying."
        ) from exc
    finally:
        tab.pending = None
        tab.call_id = None
    if isinstance(reply.get("error"), str):
        raise ToolError(reply["error"][:500])
    if not isinstance(reply.get("data"), dict):
        raise ToolError("Invalid response from web player.")
    return {**reply["data"], "project": project}
