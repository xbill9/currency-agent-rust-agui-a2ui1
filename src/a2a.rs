//! A2A protocol 1.0 (JSON-RPC binding), per a2aproject/A2A v1.0.1
//! (`specification/a2a.proto` is normative; `docs/specification.md` §9).
//!
//! Methods: SendMessage, SendStreamingMessage, GetTask, ListTasks,
//! CancelTask, SubscribeToTask. Push notifications and the extended agent
//! card are not offered and return their A2A errors.
//!
//! A2UI rides on the A2UI A2A extension v1.0: when the client's message
//! carries `metadata.a2uiRendererCapabilities["1.0"]`, each compiled view is
//! sent as a DataPart tagged `application/a2ui+json`; otherwise the reply is
//! plain text, as the extension requires.

use axum::{
    body::{Body, Bytes},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

use crate::{AppState, Message as Turn, Part as TurnPart};

pub const PROTOCOL_VERSION: &str = "1.0";
pub const A2UI_EXTENSION: &str = "https://a2ui.org/a2a-extension/a2ui/v1.0";
pub const A2UI_MIME: &str = "application/a2ui+json";
const BASIC_CATALOG: &str = "https://a2ui.org/specification/v1_0/catalogs/basic/catalog.json";
const CHARTS_CATALOG: &str = "https://a2ui.org/catalog/currency-charts/v1/catalog.json";

const COMPLETED: &str = "TASK_STATE_COMPLETED";
const WORKING: &str = "TASK_STATE_WORKING";
const CANCELED: &str = "TASK_STATE_CANCELED";
const FAILED: &str = "TASK_STATE_FAILED";

/// Tasks in creation order; each is stored in its A2A 1.0 JSON form.
#[derive(Default)]
pub struct Store {
    tasks: HashMap<String, Value>,
    order: Vec<String>,
}

impl Store {
    fn insert(&mut self, task: Value) {
        let id = task["id"].as_str().unwrap_or_default().to_string();
        if !self.tasks.contains_key(&id) {
            self.order.push(id.clone());
        }
        self.tasks.insert(id, task);
    }
}

pub fn is_v1_method(method: &str) -> bool {
    matches!(
        method,
        "SendMessage"
            | "SendStreamingMessage"
            | "GetTask"
            | "ListTasks"
            | "CancelTask"
            | "SubscribeToTask"
            | "CreateTaskPushNotificationConfig"
            | "GetTaskPushNotificationConfig"
            | "ListTaskPushNotificationConfigs"
            | "DeleteTaskPushNotificationConfig"
            | "GetExtendedAgentCard"
    )
}

/// The `A2A-Version` service parameter, if the client sent one.
pub fn requested_version(headers: &HeaderMap) -> Option<String> {
    headers
        .get("a2a-version")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Versions are matched on Major.Minor; this interface serves 1.0.
pub fn serves(version: &str) -> bool {
    let mut it = version.split('.');
    it.next() == Some("1") && matches!(it.next(), None | Some("0"))
}

fn is_terminal(state: &str) -> bool {
    matches!(state, COMPLETED | FAILED | CANCELED | "TASK_STATE_REJECTED")
}

fn now() -> String {
    chrono::Utc::now()
        .format("%Y-%m-%dT%H:%M:%S%.3fZ")
        .to_string()
}

// ---------- Agent card ----------

/// Base URL the card advertises: PUBLIC_URL, else the request's own host.
fn base_url(headers: &HeaderMap) -> String {
    if let Ok(url) = std::env::var("PUBLIC_URL") {
        return url.trim_end_matches('/').to_string();
    }
    let h = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    let proto = h("x-forwarded-proto").unwrap_or("http");
    let host = h("x-forwarded-host")
        .or_else(|| h("host"))
        .unwrap_or("localhost:10000");
    format!("{proto}://{host}")
}

pub fn agent_card(headers: &HeaderMap) -> Value {
    let url = format!("{}/", base_url(headers));
    json!({
        "name": "currency_agent",
        "description": "Converts currencies and shows exchange-rate cards and trend charts as A2UI 1.0 views, using ECB reference rates from the Frankfurter API.",
        "supportedInterfaces": [
            { "url": url, "protocolBinding": "JSONRPC", "protocolVersion": PROTOCOL_VERSION },
            { "url": url, "protocolBinding": "JSONRPC", "protocolVersion": "0.3" }
        ],
        "provider": { "organization": "currency-agent-rust-agui-a2ui1", "url": "https://github.com/xbill9/currency-agent-rust-agui-a2ui1" },
        "version": "1.0.0",
        "capabilities": {
            "streaming": true,
            "pushNotifications": false,
            "extendedAgentCard": false,
            "extensions": [{
                "uri": A2UI_EXTENSION,
                "description": "Rate cards and trend charts as A2UI v1.0 views",
                "required": false,
                "params": { "supportedCatalogIds": [BASIC_CATALOG, CHARTS_CATALOG], "acceptsInlineCatalogs": false }
            }]
        },
        "defaultInputModes": ["text/plain", "application/json"],
        "defaultOutputModes": ["text/plain", A2UI_MIME],
        "skills": [{
            "id": "currency_exchange",
            "name": "Currency exchange",
            "description": "Converts amounts between currencies, gives the latest rate and shows rate history as a chart.",
            "tags": ["currency", "exchange rates", "a2ui"],
            "examples": ["How much is 250 USD in EUR?", "Show the USD to JPY trend over the last 30 days"]
        }]
    })
}

// ---------- JSON-RPC envelope and errors ----------

fn rpc_error(code: i64, message: &str) -> Value {
    json!({ "code": code, "message": message })
}

/// A2A errors carry a google.rpc.ErrorInfo in `data` (spec §9.5).
fn a2a_error(code: i64, reason: &str, message: &str, metadata: Value) -> Value {
    json!({
        "code": code,
        "message": message,
        "data": [{
            "@type": "type.googleapis.com/google.rpc.ErrorInfo",
            "reason": reason,
            "domain": "a2a-protocol.org",
            "metadata": metadata
        }]
    })
}

fn task_not_found(id: &str) -> Value {
    a2a_error(
        -32001,
        "TASK_NOT_FOUND",
        "Task not found",
        json!({ "taskId": id }),
    )
}

fn unsupported(message: &str) -> Value {
    a2a_error(-32004, "UNSUPPORTED_OPERATION", message, json!({}))
}

pub fn version_not_supported(id: Value, version: &str) -> Response {
    json_response(
        id,
        Err(a2a_error(
            -32009,
            "VERSION_NOT_SUPPORTED",
            &format!("A2A version {version} is not supported; this agent serves 1.0 and 0.3"),
            json!({ "requestedVersion": version, "supportedVersions": "1.0,0.3" }),
        )),
        false,
    )
}

fn json_response(id: Value, result: Result<Value, Value>, a2ui_used: bool) -> Response {
    let body = match result {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": e }),
    };
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    if a2ui_used {
        headers.insert("a2a-extensions", HeaderValue::from_static(A2UI_EXTENSION));
    }
    (StatusCode::OK, headers, body.to_string()).into_response()
}

fn sse_frame(id: &Value, result: Value) -> Bytes {
    Bytes::from(format!(
        "data: {}\n\n",
        json!({ "jsonrpc": "2.0", "id": id, "result": result })
    ))
}

fn sse_response(
    rx: tokio::sync::mpsc::Receiver<Result<Bytes, std::convert::Infallible>>,
    a2ui: bool,
) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/event-stream"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    if a2ui {
        headers.insert("a2a-extensions", HeaderValue::from_static(A2UI_EXTENSION));
    }
    let stream = tokio_stream::wrappers::ReceiverStream::new(rx);
    (StatusCode::OK, headers, Body::from_stream(stream)).into_response()
}

// ---------- Messages and parts ----------

/// The renderer offers A2UI 1.0 for this turn (extension §"Capability scoping").
fn renderer_offers_a2ui(message: &Value) -> bool {
    let has = |meta: &Value| {
        meta.get("a2uiRendererCapabilities")
            .and_then(|c| c.get("1.0"))
            .is_some()
    };
    has(&message["metadata"])
        || message["parts"]
            .as_array()
            .is_some_and(|parts| parts.iter().any(|p| has(&p["metadata"])))
}

fn is_a2ui_part(part: &Value) -> bool {
    part["metadata"]["mimeType"] == A2UI_MIME || part["mediaType"] == A2UI_MIME
}

/// Text the model sees for one A2A message.
fn message_text(message: &Value) -> String {
    let mut out = Vec::new();
    for part in message["parts"].as_array().into_iter().flatten() {
        if let Some(t) = part["text"].as_str() {
            out.push(t.to_string());
        } else if part.get("data").is_some() {
            if is_a2ui_part(part) {
                if message["role"] == "ROLE_AGENT" {
                    out.push("[A2UI view shown to the user]".to_string());
                } else {
                    // A renderer action, e.g. a button press on an earlier view.
                    out.push(format!(
                        "A2UI action from the user's view: {}",
                        part["data"]
                    ));
                }
            } else {
                out.push(format!("Data: {}", part["data"]));
            }
        } else if part.get("url").is_some() || part.get("raw").is_some() {
            let name = part["filename"].as_str().unwrap_or("file");
            out.push(format!(
                "[Attached {name}; files are not read by this agent]"
            ));
        }
    }
    out.join("\n")
}

fn to_turn(message: &Value) -> Turn {
    let role = if message["role"] == "ROLE_AGENT" {
        "agent"
    } else {
        "user"
    };
    Turn {
        role: role.to_string(),
        parts: vec![TurnPart {
            kind: "text".to_string(),
            text: message_text(message),
            data: None,
            metadata: None,
        }],
        message_id: message["messageId"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        context_id: message["contextId"].as_str().map(String::from),
        task_id: message["taskId"].as_str().map(String::from),
    }
}

/// Text components of a compiled view, in order: the plain-text fallback.
fn view_text(messages: &Value) -> String {
    let mut lines = Vec::new();
    for m in messages.as_array().into_iter().flatten() {
        for key in ["createSurface", "updateComponents"] {
            for c in m[key]["components"].as_array().into_iter().flatten() {
                if c["component"] == "Text" {
                    if let Some(t) = c["text"].as_str() {
                        lines.push(t.trim_start_matches('#').trim().to_string());
                    }
                }
            }
        }
    }
    lines.join("\n")
}

/// Splits the rendered reply into A2A parts: prose as text, each
/// `<a2ui-json>` block as an A2UI DataPart (or its text when A2UI is off).
fn reply_parts(reply: &str, a2ui: bool) -> Vec<Value> {
    let re = regex::Regex::new(r"(?s)<a2ui-json>(.*?)</a2ui-json>").unwrap();
    let mut parts = Vec::new();
    let mut text_buf = String::new();
    let mut last = 0;
    let flush = |buf: &mut String, parts: &mut Vec<Value>| {
        let t = buf.trim();
        if !t.is_empty() {
            parts.push(json!({ "text": t, "mediaType": "text/plain" }));
        }
        buf.clear();
    };
    for cap in re.captures_iter(reply) {
        let whole = cap.get(0).unwrap();
        text_buf.push_str(&reply[last..whole.start()]);
        last = whole.end();
        match serde_json::from_str::<Value>(&cap[1]) {
            Ok(msgs) if a2ui => {
                flush(&mut text_buf, &mut parts);
                parts.push(json!({
                    "data": msgs,
                    "mediaType": A2UI_MIME,
                    "metadata": { "mimeType": A2UI_MIME }
                }));
            }
            Ok(msgs) => {
                let trimmed = text_buf.trim_end().len();
                text_buf.truncate(trimmed);
                if !text_buf.is_empty() {
                    text_buf.push('\n');
                }
                text_buf.push_str(&view_text(&msgs));
                text_buf.push('\n');
            }
            Err(_) => text_buf.push_str("\n(The view could not be read.)\n"),
        }
    }
    text_buf.push_str(&reply[last..]);
    flush(&mut text_buf, &mut parts);
    if parts.is_empty() {
        parts.push(json!({ "text": "(No reply.)", "mediaType": "text/plain" }));
    }
    parts
}

fn trim_history(mut task: Value, history_length: Option<i64>) -> Value {
    if let Some(n) = history_length {
        if let Some(h) = task["history"].as_array_mut() {
            let n = n.max(0) as usize;
            if h.len() > n {
                let drop = h.len() - n;
                h.drain(..drop);
            }
        }
        if n <= 0 {
            task.as_object_mut().unwrap().remove("history");
        }
    }
    task
}

// ---------- Running a turn ----------

struct Prepared {
    task: Value,
    turns: Vec<Turn>,
    a2ui: bool,
}

/// Validates SendMessageRequest params and creates the WORKING task.
async fn prepare(state: &Arc<AppState>, params: &Value) -> Result<Prepared, Value> {
    let message = params
        .get("message")
        .ok_or_else(|| rpc_error(-32602, "Missing params.message"))?;
    let message_id = message["messageId"].as_str().filter(|s| !s.is_empty());
    if message_id.is_none() {
        return Err(rpc_error(-32602, "message.messageId is required"));
    }
    if !message["parts"].as_array().is_some_and(|p| !p.is_empty()) {
        return Err(rpc_error(-32602, "message.parts must not be empty"));
    }
    match message["role"].as_str() {
        Some("ROLE_USER") => {}
        Some(other) => {
            return Err(rpc_error(
                -32602,
                &format!("message.role must be ROLE_USER, got {other}"),
            ));
        }
        None => return Err(rpc_error(-32602, "message.role is required")),
    }

    let mut store = state.a2a.write().await;
    if let Some(task_id) = message["taskId"].as_str() {
        match store.tasks.get(task_id) {
            None => return Err(task_not_found(task_id)),
            Some(t) if is_terminal(t["status"]["state"].as_str().unwrap_or_default()) => {
                return Err(unsupported(
                    "The task is in a terminal state and cannot accept further messages",
                ));
            }
            Some(_) => {
                return Err(unsupported(
                    "The task is still running; wait for it to finish",
                ));
            }
        }
    }
    let context_id = message["contextId"]
        .as_str()
        .map(String::from)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let task_id = Uuid::new_v4().to_string();

    let mut user_msg = message.clone();
    user_msg["contextId"] = json!(context_id);
    user_msg["taskId"] = json!(task_id);

    // Earlier turns in this context, then this one.
    let mut turns: Vec<Turn> = store
        .order
        .iter()
        .filter_map(|id| store.tasks.get(id))
        .filter(|t| t["contextId"] == context_id.as_str())
        .flat_map(|t| t["history"].as_array().cloned().unwrap_or_default())
        .map(|m| to_turn(&m))
        .collect();
    turns.push(to_turn(&user_msg));

    let task = json!({
        "id": task_id,
        "contextId": context_id,
        "status": { "state": WORKING, "timestamp": now() },
        "artifacts": [],
        "history": [user_msg]
    });
    store.insert(task.clone());
    Ok(Prepared {
        task,
        turns,
        a2ui: renderer_offers_a2ui(message),
    })
}

/// Calls the model and records the finished task (unless it was canceled).
async fn complete(state: &Arc<AppState>, p: &Prepared) -> (Value, Value) {
    let reply = crate::execute_gemini_query(&state.http_client, &p.turns).await;
    let failed = reply.starts_with("Error:");
    let parts = reply_parts(&reply, p.a2ui);
    let task_id = p.task["id"].as_str().unwrap_or_default();
    let context_id = p.task["contextId"].as_str().unwrap_or_default();
    let mut agent_msg = json!({
        "messageId": Uuid::new_v4().to_string(),
        "contextId": context_id,
        "taskId": task_id,
        "role": "ROLE_AGENT",
        "parts": parts.clone()
    });
    if p.a2ui {
        agent_msg["extensions"] = json!([A2UI_EXTENSION]);
    }
    let artifact = json!({
        "artifactId": Uuid::new_v4().to_string(),
        "name": "reply",
        "parts": parts
    });

    let mut store = state.a2a.write().await;
    let mut task = store
        .tasks
        .get(task_id)
        .cloned()
        .unwrap_or_else(|| p.task.clone());
    if task["status"]["state"] == CANCELED {
        return (task, artifact);
    }
    if failed {
        task["status"] = json!({ "state": FAILED, "timestamp": now(), "message": agent_msg });
    } else {
        task["status"] = json!({ "state": COMPLETED, "timestamp": now() });
        task["artifacts"] = json!([artifact]);
        task["history"].as_array_mut().unwrap().push(agent_msg);
    }
    store.insert(task.clone());
    (task, artifact)
}

// ---------- Method dispatch ----------

pub async fn handle(state: Arc<AppState>, request: Value) -> Response {
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    if request["jsonrpc"] != "2.0" || !request["method"].is_string() {
        return json_response(
            id,
            Err(rpc_error(-32600, "Invalid JSON-RPC 2.0 request")),
            false,
        );
    }
    let method = request["method"].as_str().unwrap().to_string();
    let params = request.get("params").cloned().unwrap_or(json!({}));
    tracing::info!("A2A 1.0 {}", method);

    match method.as_str() {
        "SendMessage" => send_message(state, id, params).await,
        "SendStreamingMessage" => send_streaming(state, id, params).await,
        "GetTask" => get_task(state, id, params).await,
        "ListTasks" => list_tasks(state, id, params).await,
        "CancelTask" => cancel_task(state, id, params).await,
        "SubscribeToTask" => subscribe(state, id, params).await,
        "CreateTaskPushNotificationConfig"
        | "GetTaskPushNotificationConfig"
        | "ListTaskPushNotificationConfigs"
        | "DeleteTaskPushNotificationConfig" => json_response(
            id,
            Err(a2a_error(
                -32003,
                "PUSH_NOTIFICATION_NOT_SUPPORTED",
                "Push notifications are not supported",
                json!({}),
            )),
            false,
        ),
        "GetExtendedAgentCard" => json_response(
            id,
            Err(a2a_error(
                -32007,
                "EXTENDED_AGENT_CARD_NOT_CONFIGURED",
                "No extended agent card is configured",
                json!({}),
            )),
            false,
        ),
        _ => json_response(
            id,
            Err(rpc_error(-32601, &format!("Method not found: {method}"))),
            false,
        ),
    }
}

async fn send_message(state: Arc<AppState>, id: Value, params: Value) -> Response {
    let p = match prepare(&state, &params).await {
        Ok(p) => p,
        Err(e) => return json_response(id, Err(e), false),
    };
    let history_length = params["configuration"]["historyLength"].as_i64();
    if params["configuration"]["returnImmediately"].as_bool() == Some(true) {
        let task = p.task.clone();
        let st = state.clone();
        tokio::spawn(async move {
            complete(&st, &p).await;
        });
        return json_response(
            id,
            Ok(json!({ "task": trim_history(task, history_length) })),
            false,
        );
    }
    let (task, _) = complete(&state, &p).await;
    json_response(
        id,
        Ok(json!({ "task": trim_history(task, history_length) })),
        p.a2ui,
    )
}

async fn send_streaming(state: Arc<AppState>, id: Value, params: Value) -> Response {
    let p = match prepare(&state, &params).await {
        Ok(p) => p,
        Err(e) => return json_response(id, Err(e), false),
    };
    let (tx, rx) = tokio::sync::mpsc::channel(16);
    let a2ui = p.a2ui;
    tokio::spawn(async move {
        // The stream begins with the Task and closes at a terminal state (§3.1.2).
        let _ = tx.send(Ok(sse_frame(&id, json!({ "task": p.task })))).await;
        let (task, artifact) = complete(&state, &p).await;
        emit_finish(&tx, &id, &task, artifact).await;
    });
    sse_response(rx, a2ui)
}

async fn emit_finish(
    tx: &tokio::sync::mpsc::Sender<Result<Bytes, std::convert::Infallible>>,
    id: &Value,
    task: &Value,
    artifact: Value,
) {
    let (task_id, context_id) = (task["id"].clone(), task["contextId"].clone());
    if task["status"]["state"] == COMPLETED {
        let _ = tx
            .send(Ok(sse_frame(id, json!({ "artifactUpdate": {
                "taskId": task_id, "contextId": context_id, "artifact": artifact, "lastChunk": true
            }}))))
            .await;
    }
    let _ = tx
        .send(Ok(sse_frame(
            id,
            json!({ "statusUpdate": {
                "taskId": task_id, "contextId": context_id, "status": task["status"]
            }}),
        )))
        .await;
}

async fn get_task(state: Arc<AppState>, id: Value, params: Value) -> Response {
    let Some(task_id) = params["id"].as_str() else {
        return json_response(id, Err(rpc_error(-32602, "params.id is required")), false);
    };
    let store = state.a2a.read().await;
    match store.tasks.get(task_id) {
        Some(t) => json_response(
            id,
            Ok(trim_history(t.clone(), params["historyLength"].as_i64())),
            false,
        ),
        None => json_response(id, Err(task_not_found(task_id)), false),
    }
}

async fn list_tasks(state: Arc<AppState>, id: Value, params: Value) -> Response {
    let page_size = params["pageSize"].as_i64().unwrap_or(50).clamp(1, 100) as usize;
    let offset: usize = match params["pageToken"].as_str().filter(|s| !s.is_empty()) {
        None => 0,
        Some(tok) => match tok.parse() {
            Ok(n) => n,
            Err(_) => return json_response(id, Err(rpc_error(-32602, "Invalid pageToken")), false),
        },
    };
    let include_artifacts = params["includeArtifacts"].as_bool().unwrap_or(false);
    let store = state.a2a.read().await;
    // Most recently created first.
    let matching: Vec<Value> = store
        .order
        .iter()
        .rev()
        .filter_map(|tid| store.tasks.get(tid))
        .filter(|t| {
            params["contextId"]
                .as_str()
                .is_none_or(|c| t["contextId"] == c)
        })
        .filter(|t| {
            params["status"]
                .as_str()
                .is_none_or(|s| t["status"]["state"] == s)
        })
        .cloned()
        .collect();
    let total = matching.len();
    let tasks: Vec<Value> = matching
        .into_iter()
        .skip(offset)
        .take(page_size)
        .map(|mut t| {
            if !include_artifacts {
                t.as_object_mut().unwrap().remove("artifacts");
            }
            trim_history(t, params["historyLength"].as_i64())
        })
        .collect();
    let next = if offset + tasks.len() < total {
        (offset + tasks.len()).to_string()
    } else {
        String::new()
    };
    json_response(
        id,
        Ok(
            json!({ "tasks": tasks, "nextPageToken": next, "pageSize": page_size, "totalSize": total }),
        ),
        false,
    )
}

async fn cancel_task(state: Arc<AppState>, id: Value, params: Value) -> Response {
    let Some(task_id) = params["id"].as_str() else {
        return json_response(id, Err(rpc_error(-32602, "params.id is required")), false);
    };
    let mut store = state.a2a.write().await;
    let Some(mut task) = store.tasks.get(task_id).cloned() else {
        return json_response(id, Err(task_not_found(task_id)), false);
    };
    if is_terminal(task["status"]["state"].as_str().unwrap_or_default()) {
        return json_response(
            id,
            Err(a2a_error(
                -32002,
                "TASK_NOT_CANCELABLE",
                "The task is already in a terminal state",
                json!({ "taskId": task_id }),
            )),
            false,
        );
    }
    task["status"] = json!({ "state": CANCELED, "timestamp": now() });
    store.insert(task.clone());
    json_response(id, Ok(task), false)
}

async fn subscribe(state: Arc<AppState>, id: Value, params: Value) -> Response {
    let Some(task_id) = params["id"].as_str().map(String::from) else {
        return json_response(id, Err(rpc_error(-32602, "params.id is required")), false);
    };
    let first = match state.a2a.read().await.tasks.get(&task_id).cloned() {
        None => return json_response(id, Err(task_not_found(&task_id)), false),
        Some(t) if is_terminal(t["status"]["state"].as_str().unwrap_or_default()) => {
            return json_response(
                id,
                Err(unsupported("The task is in a terminal state")),
                false,
            );
        }
        Some(t) => t,
    };
    let (tx, rx) = tokio::sync::mpsc::channel(16);
    tokio::spawn(async move {
        let _ = tx.send(Ok(sse_frame(&id, json!({ "task": first })))).await;
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            let Some(t) = state.a2a.read().await.tasks.get(&task_id).cloned() else {
                return;
            };
            if is_terminal(t["status"]["state"].as_str().unwrap_or_default()) {
                let artifact = t["artifacts"].get(0).cloned().unwrap_or(Value::Null);
                emit_finish(&tx, &id, &t, artifact).await;
                return;
            }
            if tx.is_closed() {
                return;
            }
        }
    });
    sse_response(rx, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_matching() {
        assert!(serves("1.0"));
        assert!(serves("1"));
        assert!(!serves("0.3"));
        assert!(!serves("1.1"));
        assert!(!serves("2.0"));
    }

    #[test]
    fn a2ui_blocks_become_data_parts_only_when_offered() {
        let reply = "Here you go.\n<a2ui-json>[{\"version\":\"1.0\",\"createSurface\":{\"surfaceId\":\"main\",\"components\":[{\"id\":\"t\",\"component\":\"Text\",\"text\":\"### 1 USD = 0.9 EUR\"}]}}]</a2ui-json>";
        let on = reply_parts(reply, true);
        assert_eq!(on.len(), 2);
        assert_eq!(on[0]["text"], "Here you go.");
        assert_eq!(on[1]["metadata"]["mimeType"], A2UI_MIME);
        assert!(on[1]["data"].is_array());
        assert!(on.iter().all(|p| p.get("kind").is_none()));

        let off = reply_parts(reply, false);
        assert_eq!(off.len(), 1);
        assert_eq!(off[0]["text"], "Here you go.\n1 USD = 0.9 EUR");
    }

    #[test]
    fn renderer_capabilities_are_read_from_message_metadata() {
        let with = json!({"metadata": {"a2uiRendererCapabilities": {"1.0": {"supportedCatalogIds": []}}}, "parts": []});
        let other_version =
            json!({"metadata": {"a2uiRendererCapabilities": {"0.9": {}}}, "parts": []});
        assert!(renderer_offers_a2ui(&with));
        assert!(!renderer_offers_a2ui(&other_version));
        assert!(!renderer_offers_a2ui(&json!({"parts": [{"text": "hi"}]})));
    }

    #[test]
    fn history_trimming() {
        let t = json!({"id": "a", "history": [1, 2, 3]});
        assert_eq!(trim_history(t.clone(), Some(2))["history"], json!([2, 3]));
        assert!(trim_history(t.clone(), Some(0)).get("history").is_none());
        assert_eq!(trim_history(t, None)["history"], json!([1, 2, 3]));
    }
}
