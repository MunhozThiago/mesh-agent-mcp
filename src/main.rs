//! A read-only Model Context Protocol bridge for a running `meshctld`.
//!
//! The bridge deliberately talks to meshctl's versioned HTTP API instead of
//! reaching into the daemon's radio state. This keeps the MCP surface useful
//! for external clients and makes the read-only boundary easy to audit.

use anyhow::{Context, Result, bail};
use clap::Parser;
use futures_util::{SinkExt, StreamExt};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::time::{Duration, timeout};
use tokio_tungstenite::{connect_async, tungstenite::Message};

const PROTOCOL_VERSION: &str = "2025-06-18";
const SERVER_NAME: &str = "meshctl-mcp";
const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Parser)]
#[command(about = "Read-only MCP bridge for meshctld")]
struct Args {
    /// Base URL of meshctld.
    #[arg(long, env = "MESHCTL_URL", default_value = "http://127.0.0.1:7434")]
    url: String,
    /// Optional meshctl access token.
    #[arg(long, env = "MESHCTL_TOKEN", hide_env_values = true)]
    token: Option<String>,
    /// HTTP/WebSocket request timeout in milliseconds.
    #[arg(long, env = "MESHCTL_TIMEOUT_MS", default_value_t = 15_000)]
    timeout_ms: u64,
    /// Enable the explicitly allowlisted write tools. Disabled by default.
    #[arg(long, env = "MESHCTL_MCP_ALLOW_WRITE", default_value_t = false)]
    allow_write: bool,
    /// Minimum delay between write operations.
    #[arg(
        long,
        env = "MESHCTL_MCP_WRITE_MIN_INTERVAL_MS",
        default_value_t = 1_000
    )]
    write_min_interval_ms: u64,
}

#[derive(Clone)]
struct ApiClient {
    client: Client,
    base_url: String,
    token: Option<String>,
    allow_write: bool,
    write_min_interval: Duration,
    last_write: Arc<Mutex<Option<Instant>>>,
}

impl ApiClient {
    fn new(
        base_url: String,
        token: Option<String>,
        timeout_ms: u64,
        allow_write: bool,
        write_min_interval_ms: u64,
    ) -> Result<Self> {
        let base_url = base_url.trim_end_matches('/').to_owned();
        let parsed = reqwest::Url::parse(&base_url).context("invalid meshctl URL")?;
        if !matches!(parsed.scheme(), "http" | "https") {
            bail!("meshctl URL must use http or https");
        }
        Ok(Self {
            client: Client::builder()
                .user_agent(format!("{SERVER_NAME}/{SERVER_VERSION}"))
                .timeout(Duration::from_millis(timeout_ms.max(1)))
                .build()?,
            base_url,
            token,
            allow_write,
            write_min_interval: Duration::from_millis(write_min_interval_ms),
            last_write: Arc::new(Mutex::new(None)),
        })
    }

    async fn get(&self, path: &str, query: &[(&str, String)]) -> Result<Value> {
        self.get_url(&format!("{}/api/v1/{path}", self.base_url), query)
            .await
    }

    async fn get_url(&self, url: &str, query: &[(&str, String)]) -> Result<Value> {
        let mut request = self.client.get(url).query(query);
        if let Some(token) = &self.token {
            request = request.header("x-meshctl-token", token);
        }
        let response = request.send().await.context("requesting meshctl")?;
        let status = response.status();
        let body = response
            .json::<Value>()
            .await
            .context("decoding meshctl response")?;
        if !status.is_success() {
            return Err(ApiError { status, body }.into());
        }
        Ok(body)
    }

    async fn post(&self, path: &str, body: Value) -> Result<Value> {
        if !self.allow_write {
            bail!(
                "write operations are disabled; restart with --allow-write after reviewing the policy"
            )
        }
        {
            let mut last = self
                .last_write
                .lock()
                .map_err(|_| anyhow::anyhow!("write limiter is unavailable"))?;
            if let Some(previous) = *last {
                let elapsed = previous.elapsed();
                if elapsed < self.write_min_interval {
                    bail!(
                        "write rate limit: retry in {} ms",
                        (self.write_min_interval - elapsed).as_millis()
                    )
                }
            }
            *last = Some(Instant::now());
        }
        eprintln!("meshctl-mcp audit: write operation={path}");
        let url = format!("{}/api/v1/{path}", self.base_url);
        let mut request = self.client.post(url).json(&body);
        if let Some(token) = &self.token {
            request = request.header("x-meshctl-token", token);
        }
        let response = request.send().await.context("requesting meshctl")?;
        let status = response.status();
        let body = response
            .json::<Value>()
            .await
            .context("decoding meshctl response")?;
        if !status.is_success() {
            return Err(ApiError { status, body }.into());
        }
        Ok(body)
    }

    async fn compatibility(&self) -> Result<Value> {
        let spec = self
            .get_url(&format!("{}/api/openapi.json", self.base_url), &[])
            .await?;
        let paths = spec
            .get("paths")
            .and_then(Value::as_object)
            .context("meshctl OpenAPI response has no paths object")?;
        let required = [
            "/api/v1/radios",
            "/api/v1/radios/{radio}",
            "/api/v1/radios/{radio}/status",
            "/api/v1/radios/{radio}/channels",
            "/api/v1/radios/{radio}/nodes",
            "/api/v1/radios/{radio}/packets",
            "/api/v1/radios/{radio}/packets/{id}/routes",
            "/api/v1/events",
        ];
        let missing: Vec<_> = required
            .iter()
            .filter(|path| !paths.contains_key(**path))
            .collect();
        Ok(json!({
            "compatible": missing.is_empty(),
            "api_version": "/api/v1",
            "meshctl_version": spec.get("info").and_then(|info| info.get("version")),
            "missing_paths": missing,
        }))
    }

    async fn events(&self, duration_ms: u64) -> Result<Value> {
        let ws_url = self
            .base_url
            .replacen("https://", "wss://", 1)
            .replacen("http://", "ws://", 1)
            + "/api/v1/events";
        let (mut socket, _) = connect_async(&ws_url)
            .await
            .context("connecting to meshctl events")?;
        socket
            .send(Message::Text(
                serde_json::to_string(&json!({"token": self.token}))?.into(),
            ))
            .await
            .context("authenticating meshctl events")?;
        let deadline = Duration::from_millis(duration_ms.clamp(1, 60_000));
        let read = async {
            let mut events = Vec::new();
            while let Some(message) = socket.next().await {
                match message.context("reading meshctl event")? {
                    Message::Text(text) => {
                        let event: Value =
                            serde_json::from_str(&text).context("decoding meshctl event")?;
                        if event.get("type") == Some(&Value::String("ready".into())) {
                            continue;
                        }
                        events.push(event);
                    }
                    Message::Close(_) => break,
                    _ => {}
                }
            }
            Ok::<_, anyhow::Error>(events)
        };
        Ok(
            json!({"duration_ms": deadline.as_millis(), "events": timeout(deadline, read).await.unwrap_or_else(|_| Ok(Vec::new()))?}),
        )
    }
}

#[derive(Debug)]
struct ApiError {
    status: StatusCode,
    body: Value,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "meshctl returned {}: {}", self.status, self.body)
    }
}

impl std::error::Error for ApiError {}

#[derive(Debug, Deserialize)]
struct RpcRequest {
    jsonrpc: String,
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Debug, Serialize)]
struct RpcResponse {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<RpcError>,
}

#[derive(Debug, Serialize)]
struct RpcError {
    code: i32,
    message: String,
}

impl RpcResponse {
    fn result(id: Value, result: Value) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: Some(result),
            error: None,
        }
    }

    fn error(id: Value, code: i32, message: impl Into<String>) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(RpcError {
                code,
                message: message.into(),
            }),
        }
    }
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false
        }
    })
}

fn tools(allow_write: bool) -> Value {
    let mut available = vec![
        tool(
            "list_radios",
            "List radios configured in meshctl and their connection state.",
            json!({}),
            &[],
        ),
        tool(
            "get_radio",
            "Get one configured radio and its connection state.",
            json!({ "radio": { "type": "integer", "description": "meshctl radio id" } }),
            &["radio"],
        ),
        tool(
            "get_radio_status",
            "Get the current status reported by one radio.",
            json!({ "radio": { "type": "integer", "description": "meshctl radio id" } }),
            &["radio"],
        ),
        tool(
            "list_channels",
            "List channels configured on a radio. Use this before sending to a channel so the destination is explicit.",
            json!({ "radio": { "type": "integer", "description": "meshctl radio id" } }),
            &["radio"],
        ),
        tool(
            "list_nodes",
            "List nodes known by a radio, newest heard first.",
            json!({ "radio": { "type": "integer", "description": "meshctl radio id" } }),
            &["radio"],
        ),
        tool(
            "list_packets",
            "Read recent packets retained by a radio. This is observational and does not transmit.",
            json!({
                "radio": { "type": "integer", "description": "meshctl radio id" },
                "limit": { "type": "integer", "minimum": 1, "maximum": 1000 },
                "kind": { "type": "string" },
                "channel": { "type": "integer", "minimum": 0 },
                "reach": { "type": "string", "enum": ["direct", "mesh", "mqtt"] },
                "node": { "type": "integer", "minimum": 0 },
                "not_from": { "type": "integer", "minimum": 0 }
            }),
            &["radio"],
        ),
        tool(
            "list_routes",
            "Read routes recorded for one retained packet. This is observational and does not transmit.",
            json!({
                "radio": { "type": "integer", "description": "meshctl radio id" },
                "packet": { "type": "integer", "minimum": 0 }
            }),
            &["radio", "packet"],
        ),
        tool(
            "check_compatibility",
            "Check that the connected meshctl exposes the read-only API required by this MCP server.",
            json!({}),
            &[],
        ),
        tool(
            "watch_events",
            "Collect live meshctl events for a short period. This is observational and does not transmit.",
            json!({
                "duration_ms": { "type": "integer", "minimum": 1, "maximum": 60000, "default": 5000 }
            }),
            &[],
        ),
    ];
    if allow_write {
        available.extend([
            tool("send_text", "Send a text message through a selected meshctl radio. Airtime and recipient are caller responsibility.", json!({
                "radio": { "type": "integer" }, "text": { "type": "string", "minLength": 1, "maxLength": 200 },
                "channel": { "type": "integer", "minimum": 0 }, "node": { "type": "integer", "minimum": 0 }
            }), &["radio", "text"]),
            tool("request_node", "Ask a node for information through a selected meshctl radio.", json!({
                "radio": { "type": "integer" }, "node": { "type": "integer", "minimum": 1 },
                "kind": { "type": "string", "enum": ["nodeinfo", "position", "telemetry", "neighbors", "traceroute"] },
                "channel": { "type": "integer", "minimum": 0 }, "seconds": { "type": "integer", "minimum": 1 }
            }), &["radio", "node", "kind"])
        ]);
    }
    json!({ "tools": available })
}

fn integer(params: &Value, name: &str) -> Result<i64> {
    params
        .get(name)
        .and_then(Value::as_i64)
        .with_context(|| format!("missing integer parameter: {name}"))
}

fn query(params: &Value, name: &'static str) -> Vec<(&'static str, String)> {
    params
        .get(name)
        .and_then(Value::as_str)
        .map(|v| vec![(name, v.to_owned())])
        .unwrap_or_default()
}

async fn call_tool(api: &ApiClient, name: &str, params: &Value) -> Result<Value> {
    let radio = || integer(params, "radio");
    match name {
        "list_radios" => api.get("radios", &[]).await,
        "get_radio" => api.get(&format!("radios/{}", radio()?), &[]).await,
        "get_radio_status" => api.get(&format!("radios/{}/status", radio()?), &[]).await,
        "list_channels" => api.get(&format!("radios/{}/channels", radio()?), &[]).await,
        "list_nodes" => api.get(&format!("radios/{}/nodes", radio()?), &[]).await,
        "list_packets" => {
            let mut q = Vec::new();
            for key in ["limit", "channel", "node", "not_from"] {
                if let Some(value) = params.get(key).and_then(Value::as_i64) {
                    q.push((key, value.to_string()));
                }
            }
            for key in ["kind", "reach"] {
                q.extend(query(params, key));
            }
            api.get(&format!("radios/{}/packets", radio()?), &q).await
        }
        "list_routes" => {
            api.get(
                &format!(
                    "radios/{}/packets/{}/routes",
                    radio()?,
                    integer(params, "packet")?
                ),
                &[],
            )
            .await
        }
        "check_compatibility" => api.compatibility().await,
        "watch_events" => {
            api.events(
                params
                    .get("duration_ms")
                    .and_then(Value::as_u64)
                    .unwrap_or(5_000),
            )
            .await
        }
        "send_text" => {
            let text = params
                .get("text")
                .and_then(Value::as_str)
                .context("missing text")?;
            if text.is_empty() || text.len() > 200 {
                bail!("text must contain between 1 and 200 UTF-8 bytes")
            }
            let channel = params.get("channel").and_then(Value::as_u64);
            let node = params.get("node").and_then(Value::as_u64);
            if channel.is_some() == node.is_some() {
                bail!("exactly one of channel or node is required")
            }
            let mut body = json!({ "text": text });
            for key in ["channel", "node"] {
                if let Some(value) = params.get(key).and_then(Value::as_u64) {
                    body[key] = json!(value);
                }
            }
            api.post(&format!("radios/{}/messages", radio()?), body)
                .await
        }
        "request_node" => {
            let node = params
                .get("node")
                .and_then(Value::as_u64)
                .context("missing node")?;
            if node == 0 || node > u32::MAX as u64 {
                bail!("node must be a non-zero 32-bit node number")
            }
            let kind = params
                .get("kind")
                .and_then(Value::as_str)
                .context("missing kind")?;
            if ![
                "nodeinfo",
                "position",
                "telemetry",
                "neighbors",
                "traceroute",
            ]
            .contains(&kind)
            {
                bail!("unsupported request kind")
            }
            let mut body = json!({ "node": node, "kind": kind });
            for key in ["channel", "seconds"] {
                if let Some(value) = params.get(key).and_then(Value::as_u64) {
                    body[key] = json!(value);
                }
            }
            api.post(&format!("radios/{}/requests", radio()?), body)
                .await
        }
        _ => bail!("unknown tool: {name}"),
    }
}

async fn handle(api: &ApiClient, request: RpcRequest) -> Option<RpcResponse> {
    if request.jsonrpc != "2.0" {
        return request
            .id
            .map(|id| RpcResponse::error(id, -32600, "invalid JSON-RPC version"));
    }
    let id = request.id.clone()?;
    let response = match request.method.as_str() {
        "initialize" => RpcResponse::result(
            id,
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": SERVER_NAME, "version": SERVER_VERSION },
                "instructions": "This server exposes read-only meshctl observation tools. It cannot send messages or change radio configuration."
            }),
        ),
        "tools/list" => RpcResponse::result(id, tools(api.allow_write)),
        "tools/call" => {
            let name = request
                .params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let arguments = request.params.get("arguments").unwrap_or(&Value::Null);
            match call_tool(api, name, arguments).await {
                Ok(value) => RpcResponse::result(
                    id,
                    json!({ "content": [{ "type": "text", "text": serde_json::to_string_pretty(&value).unwrap() }], "structuredContent": value }),
                ),
                Err(error) => RpcResponse::result(
                    id,
                    json!({ "isError": true, "content": [{ "type": "text", "text": error.to_string() }] }),
                ),
            }
        }
        "notifications/initialized" | "notifications/cancelled" => return None,
        "ping" => RpcResponse::result(id, json!({})),
        _ => RpcResponse::error(id, -32601, format!("method not found: {}", request.method)),
    };
    Some(response)
}

async fn run(api: ApiClient) -> Result<()> {
    let stdin = BufReader::new(tokio::io::stdin());
    let mut lines = stdin.lines();
    let mut stdout = tokio::io::stdout();
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        let request: RpcRequest = match serde_json::from_str(&line) {
            Ok(request) => request,
            Err(error) => {
                let response = serde_json::to_string(&RpcResponse::error(
                    Value::Null,
                    -32700,
                    error.to_string(),
                ))?;
                stdout.write_all(response.as_bytes()).await?;
                stdout.write_all(b"\n").await?;
                stdout.flush().await?;
                continue;
            }
        };
        if let Some(response) = handle(&api, request).await {
            let response = serde_json::to_string(&response)?;
            stdout.write_all(response.as_bytes()).await?;
            stdout.write_all(b"\n").await?;
            stdout.flush().await?;
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    run(ApiClient::new(
        args.url,
        args.token,
        args.timeout_ms,
        args.allow_write,
        args.write_min_interval_ms,
    )?)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{header, method, path},
    };

    #[test]
    fn tool_surface_is_read_only_and_has_required_parameters() {
        let tools = tools(false)["tools"].as_array().unwrap().to_vec();
        assert_eq!(tools.len(), 9);
        assert!(
            tools
                .iter()
                .all(|tool| tool["name"].as_str().unwrap().starts_with("list_")
                    || tool["name"] == "get_radio"
                    || tool["name"] == "get_radio_status"
                    || tool["name"] == "check_compatibility"
                    || tool["name"] == "watch_events")
        );
        assert_eq!(
            tools.iter().find(|t| t["name"] == "list_nodes").unwrap()["inputSchema"]["required"],
            json!(["radio"])
        );
    }

    #[tokio::test]
    async fn client_sends_token_and_reads_json() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/v1/radios/7/nodes"))
            .and(header("x-meshctl-token", "secret"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([{"num": 7}])))
            .mount(&server)
            .await;
        let api = ApiClient::new(server.uri(), Some("secret".into()), 1_000, false, 1_000).unwrap();
        let value = call_tool(&api, "list_nodes", &json!({"radio": 7}))
            .await
            .unwrap();
        assert_eq!(value, json!([{"num": 7}]));
    }

    #[tokio::test]
    async fn lists_channels_before_writes() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/v1/radios/7/channels"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([
                {"index": 0, "name": "Primary", "role": "PRIMARY"},
                {"index": 3, "name": "Test", "role": "SECONDARY"}
            ])))
            .mount(&server)
            .await;
        let api = ApiClient::new(server.uri(), None, 1_000, false, 1_000).unwrap();
        let value = call_tool(&api, "list_channels", &json!({"radio": 7}))
            .await
            .unwrap();
        assert_eq!(value[1]["name"], "Test");
        assert_eq!(value[1]["index"], 3);
    }

    #[tokio::test]
    async fn client_reports_api_errors() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/v1/radios"))
            .respond_with(ResponseTemplate::new(401).set_body_json(json!({"error":"unauthorized"})))
            .mount(&server)
            .await;
        let api = ApiClient::new(server.uri(), None, 1_000, false, 1_000).unwrap();
        let error = call_tool(&api, "list_radios", &json!({}))
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("401 Unauthorized"));
        assert!(error.contains("unauthorized"));
    }

    #[tokio::test]
    async fn compatibility_checks_the_published_openapi_contract() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/openapi.json"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "info": {"version": "0.7.0"},
                "paths": {
                    "/api/v1/radios": {},
                    "/api/v1/radios/{radio}": {},
                    "/api/v1/radios/{radio}/status": {},
                    "/api/v1/radios/{radio}/channels": {},
                    "/api/v1/radios/{radio}/nodes": {},
                    "/api/v1/radios/{radio}/packets": {},
                    "/api/v1/radios/{radio}/packets/{id}/routes": {},
                    "/api/v1/events": {}
                }
            })))
            .mount(&server)
            .await;
        let api = ApiClient::new(server.uri(), None, 1_000, false, 1_000).unwrap();
        let result = api.compatibility().await.unwrap();
        assert_eq!(result["compatible"], true);
        assert_eq!(result["meshctl_version"], "0.7.0");
    }

    #[tokio::test]
    async fn protocol_handles_initialize_and_unknown_tools() {
        let api =
            ApiClient::new("http://127.0.0.1:7434".into(), None, 1_000, false, 1_000).unwrap();
        let initialize = handle(
            &api,
            serde_json::from_value(
                json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
            )
            .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(
            initialize.result.unwrap()["serverInfo"]["name"],
            SERVER_NAME
        );
        let unknown = handle(
            &api,
            serde_json::from_value(json!({"jsonrpc":"2.0","id":2,"method":"nope"})).unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(unknown.error.unwrap().code, -32601);
    }

    #[tokio::test]
    async fn writes_are_denied_by_default_and_allowlisted_when_enabled() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/v1/radios/7/messages"))
            .respond_with(ResponseTemplate::new(202).set_body_json(json!({"id": 1})))
            .mount(&server)
            .await;
        let disabled = ApiClient::new(server.uri(), None, 1_000, false, 0).unwrap();
        assert!(
            call_tool(
                &disabled,
                "send_text",
                &json!({"radio": 7, "text": "hi", "channel": 0})
            )
            .await
            .unwrap_err()
            .to_string()
            .contains("write operations are disabled")
        );
        let enabled = ApiClient::new(server.uri(), None, 1_000, true, 0).unwrap();
        assert_eq!(
            call_tool(
                &enabled,
                "send_text",
                &json!({"radio": 7, "text": "hi", "channel": 0})
            )
            .await
            .unwrap(),
            json!({"id": 1})
        );
    }
}
