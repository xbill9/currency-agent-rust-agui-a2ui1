"""A2A 1.0 conformance check of the Rust agent with the official a2a-sdk client.

    pip install "a2a-sdk[http-server]==1.3.1"
    python3 tests/a2a_v1_sdk_check.py [AGENT_URL]   # default http://localhost:10000

Each check prints PASS/FAIL; the exit code is the number of failures.
Calls Gemini through the agent (a few requests).
"""

import asyncio
import json
import sys
import uuid

import httpx
from google.protobuf import json_format, struct_pb2

from a2a.client import ClientConfig, create_client
from a2a.types import (
    CancelTaskRequest,
    GetTaskRequest,
    ListTasksRequest,
    Message,
    Part,
    Role,
    SendMessageRequest,
    SubscribeToTaskRequest,
    TaskState,
)

URL = sys.argv[1] if len(sys.argv) > 1 else "http://localhost:10000"
A2UI_EXT = "https://a2ui.org/a2a-extension/a2ui/v1.0"
A2UI_MIME = "application/a2ui+json"
failures = 0


def check(name, ok, detail=""):
    global failures
    print(("PASS " if ok else "FAIL ") + name + (f"  [{detail}]" if detail else ""))
    failures += 0 if ok else 1


def user_msg(text, context_id=None, a2ui=False):
    m = Message(role=Role.ROLE_USER, message_id=str(uuid.uuid4()), parts=[Part(text=text)])
    if context_id:
        m.context_id = context_id
    if a2ui:
        meta = struct_pb2.Struct()
        meta.update({"a2uiRendererCapabilities": {"1.0": {"supportedCatalogIds": [
            "https://a2ui.org/specification/v1_0/catalogs/basic/catalog.json",
            "https://a2ui.org/catalog/currency-charts/v1/catalog.json"]}}})
        m.metadata.CopyFrom(meta)
    return m


def a2ui_parts(parts):
    return [p for p in parts if p.HasField("data") and p.metadata["mimeType"] == A2UI_MIME]


async def main():
    async with httpx.AsyncClient(timeout=180) as http:
        # Agent card shape
        card = (await http.get(f"{URL}/.well-known/agent-card.json")).json()
        ifaces = card.get("supportedInterfaces", [])
        check("card: supportedInterfaces lists JSONRPC 1.0",
              any(i["protocolBinding"] == "JSONRPC" and i["protocolVersion"] == "1.0" for i in ifaces),
              json.dumps(ifaces))
        check("card: no 0.3 top-level fields",
              not any(k in card for k in ("protocolVersion", "preferredTransport", "url")))
        check("card: advertises the A2UI v1.0 extension",
              any(e["uri"] == A2UI_EXT for e in card["capabilities"].get("extensions", [])))

        streaming = await create_client(URL, client_config=ClientConfig(httpx_client=http, streaming=True))
        blocking = await create_client(URL, client_config=ClientConfig(httpx_client=http, streaming=False))
        check("sdk: create_client resolved the card", streaming is not None)

        # 1. Streaming with A2UI offered: Task first, then artifact, then COMPLETED
        events = [e async for e in streaming.send_message(SendMessageRequest(
            message=user_msg("Show the USD to EUR trend over the last 7 days", a2ui=True)))]
        kinds = [e.WhichOneof("payload") for e in events]
        check("stream: begins with task", kinds[:1] == ["task"], str(kinds))
        art = [e.artifact_update.artifact for e in events if e.HasField("artifact_update")]
        last = events[-1]
        check("stream: ends with statusUpdate COMPLETED",
              last.HasField("status_update") and last.status_update.status.state == TaskState.TASK_STATE_COMPLETED,
              str(kinds))
        views = a2ui_parts(art[0].parts) if art else []
        check("stream: artifact has an A2UI DataPart", bool(views))
        if views:
            data = json_format.MessageToDict(views[0])["data"]
            names = [c["component"] for m in data for c in m.get("createSurface", {}).get("components", [])]
            check("stream: A2UI view contains LineChart", "LineChart" in names, str(names))
        task_id = events[0].task.id
        context_id = events[0].task.context_id

        # 2. Blocking, no A2UI offered: text only
        [resp] = [e async for e in blocking.send_message(SendMessageRequest(
            message=user_msg("How much is 250 USD in EUR?")))]
        t = resp.task
        check("send: task COMPLETED", t.status.state == TaskState.TASK_STATE_COMPLETED)
        parts = t.artifacts[0].parts if t.artifacts else []
        check("send: no A2UI parts when not offered", parts and not a2ui_parts(parts))
        text = " ".join(p.text for p in parts if p.HasField("text"))
        check("send: text reply carries the conversion", "EUR" in text, text[:120])
        check("send: history has user then agent",
              [m.role for m in t.history] == [Role.ROLE_USER, Role.ROLE_AGENT])

        # 3. Multi-turn in the same context
        [resp2] = [e async for e in blocking.send_message(SendMessageRequest(
            message=user_msg("And the same amount in GBP?", context_id=t.context_id)))]
        text2 = " ".join(p.text for p in resp2.task.artifacts[0].parts if p.HasField("text"))
        check("multi-turn: follow-up answered in GBP", "GBP" in text2 and "250" in text2, text2[:120])
        check("multi-turn: same contextId", resp2.task.context_id == t.context_id)

        # 4. GetTask / ListTasks
        got = await blocking.get_task(GetTaskRequest(id=task_id, history_length=1))
        check("GetTask: returns the task", got.id == task_id and got.status.state == TaskState.TASK_STATE_COMPLETED)
        check("GetTask: historyLength=1 trims history", len(got.history) == 1)
        listed = await blocking.list_tasks(ListTasksRequest(context_id=t.context_id))
        check("ListTasks: filters by context", listed.total_size == 2 and len(listed.tasks) == 2,
              f"total_size={listed.total_size}")
        page = await blocking.list_tasks(ListTasksRequest(page_size=1))
        check("ListTasks: pagination token", len(page.tasks) == 1 and page.next_page_token != "")

        # 5. Errors through the SDK
        async def err(coro):
            try:
                await coro
                return None
            except Exception as e:  # noqa: BLE001
                return type(e).__name__ + ": " + str(e)
        e = await err(blocking.cancel_task(CancelTaskRequest(id=task_id)))
        check("CancelTask on completed -> TaskNotCancelable", e and "NotCancelable" in e, str(e))
        e = await err(blocking.get_task(GetTaskRequest(id="no-such-task")))
        check("GetTask unknown -> TaskNotFound", e and "NotFound" in e, str(e))
        e = await err(anext(streaming.subscribe(SubscribeToTaskRequest(id=task_id))))
        check("SubscribeToTask on completed -> UnsupportedOperation", e and "Unsupported" in e, str(e))
        m = user_msg("hi")
        m.task_id = task_id
        e = await err(anext(blocking.send_message(SendMessageRequest(message=m))))
        check("SendMessage to terminal task -> UnsupportedOperation", e and "Unsupported" in e, str(e))

        # 6. returnImmediately, then cancel while working
        poller = await create_client(URL, client_config=ClientConfig(httpx_client=http, streaming=False, polling=True))
        [r] = [e async for e in poller.send_message(SendMessageRequest(message=user_msg("Convert 10 CAD to JPY")))]
        check("returnImmediately: WORKING task returned", r.task.status.state == TaskState.TASK_STATE_WORKING)
        canceled = await poller.cancel_task(CancelTaskRequest(id=r.task.id))
        check("CancelTask while working -> CANCELED", canceled.status.state == TaskState.TASK_STATE_CANCELED)
        await asyncio.sleep(8)
        after = await poller.get_task(GetTaskRequest(id=r.task.id))
        check("canceled task stays CANCELED", after.status.state == TaskState.TASK_STATE_CANCELED)

        # 7. Version negotiation (raw JSON-RPC)
        body = {"jsonrpc": "2.0", "id": 1, "method": "GetTask", "params": {"id": task_id}}
        r = (await http.post(URL + "/", json=body, headers={"A2A-Version": "2.0"})).json()
        check("A2A-Version 2.0 -> -32009 VersionNotSupported",
              r.get("error", {}).get("code") == -32009 and r["error"]["data"][0]["reason"] == "VERSION_NOT_SUPPORTED",
              json.dumps(r)[:160])
        r = (await http.post(URL + "/", json={**body, "method": "Nope"}, headers={"A2A-Version": "1.0"})).json()
        check("unknown method -> -32601", r.get("error", {}).get("code") == -32601)

    print(f"\n{failures} failure(s)")
    sys.exit(failures)


asyncio.run(main())
