use async_trait::async_trait;
use mido_protocol::{JsonObject, JsonSchema, JsonValue, ToolDefinition, ToolExecutionPolicy};
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;
use thiserror::Error;
use tokio::sync::Mutex;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct McpTool {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    pub input_schema: JsonSchema,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct McpToolPage {
    pub tools: Vec<McpTool>,
    #[serde(rename = "nextCursor", skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum McpConnectionState {
    Idle,
    Connecting,
    Ready,
    Reconnecting,
    Closed,
    Failed,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct McpConnectionStatus {
    pub state: McpConnectionState,
    pub url: String,
    pub last_error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct McpToolRefreshResult {
    pub tools: Vec<McpTool>,
    pub added: Vec<McpTool>,
    pub updated: Vec<McpTool>,
    pub removed: Vec<McpTool>,
    pub unchanged: Vec<McpTool>,
}

#[derive(Debug, Error)]
pub enum McpError {
    #[error("MCP request failed: {0}")]
    Request(String),
    #[error("MCP protocol error: {0}")]
    Protocol(String),
}

#[async_trait]
pub trait McpToolClient: Send + Sync {
    async fn list_tools(&self, cursor: Option<&str>) -> Result<McpToolPage, McpError>;
    async fn call_tool(
        &self,
        name: &str,
        arguments: Option<JsonObject>,
    ) -> Result<JsonValue, McpError>;
}

#[derive(Clone)]
pub struct StreamableHttpClient {
    client: reqwest::Client,
    url: String,
    client_name: String,
    client_version: String,
    state: Arc<Mutex<ConnectionState>>,
}

#[derive(Default)]
struct ConnectionState {
    initialized: bool,
    session_id: Option<String>,
    request_id: u64,
}

impl StreamableHttpClient {
    pub fn new(
        url: impl Into<String>,
        client_name: impl Into<String>,
        client_version: impl Into<String>,
    ) -> Self {
        Self {
            client: reqwest::Client::new(),
            url: url.into(),
            client_name: client_name.into(),
            client_version: client_version.into(),
            state: Arc::new(Mutex::new(ConnectionState::default())),
        }
    }

    pub async fn connect(&self) -> Result<(), McpError> {
        let result = self
            .request(
                "initialize",
                json!({
                    "protocolVersion": "2025-06-18",
                    "capabilities": {},
                    "clientInfo": { "name": self.client_name, "version": self.client_version }
                }),
            )
            .await?;
        if result.get("serverInfo").is_none() {
            return Err(McpError::Protocol(
                "initialize response missing serverInfo".into(),
            ));
        }
        self.state.lock().await.initialized = true;
        let _ = self.request("notifications/initialized", json!({})).await;
        Ok(())
    }

    pub async fn close(&self) {
        let mut state = self.state.lock().await;
        state.initialized = false;
        state.session_id = None;
    }

    async fn request(&self, method: &str, params: Value) -> Result<Value, McpError> {
        let id = {
            let mut state = self.state.lock().await;
            state.request_id += 1;
            state.request_id
        };
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(
            ACCEPT,
            HeaderValue::from_static("application/json, text/event-stream"),
        );
        if let Some(session_id) = &self.state.lock().await.session_id {
            headers.insert(
                "mcp-session-id",
                HeaderValue::from_str(session_id)
                    .map_err(|error| McpError::Request(error.to_string()))?,
            );
        }
        let response = self
            .client
            .post(&self.url)
            .headers(headers)
            .json(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
            .send()
            .await
            .map_err(|error| McpError::Request(error.to_string()))?;
        let session_id = response
            .headers()
            .get("mcp-session-id")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let body = response
            .text()
            .await
            .map_err(|error| McpError::Request(error.to_string()))?;
        if let Some(session_id) = session_id {
            self.state.lock().await.session_id = Some(session_id);
        }
        let value = parse_mcp_body(&body)?;
        if let Some(error) = value.get("error") {
            return Err(McpError::Protocol(error.to_string()));
        }
        Ok(value.get("result").cloned().unwrap_or(value))
    }
}

#[derive(Clone)]
pub struct ManagedMcpClient {
    inner: StreamableHttpClient,
    cache: Arc<Mutex<BTreeMap<String, (McpTool, String)>>>,
    status: Arc<Mutex<McpConnectionStatus>>,
}

impl ManagedMcpClient {
    pub fn new(inner: StreamableHttpClient) -> Self {
        let url = inner.url.clone();
        Self {
            inner,
            cache: Arc::new(Mutex::new(BTreeMap::new())),
            status: Arc::new(Mutex::new(McpConnectionStatus {
                state: McpConnectionState::Idle,
                url,
                last_error: None,
            })),
        }
    }

    pub async fn connect(&self) -> Result<(), McpError> {
        self.status.lock().await.state = McpConnectionState::Connecting;
        match self.inner.connect().await {
            Ok(()) => {
                self.status.lock().await.state = McpConnectionState::Ready;
                Ok(())
            }
            Err(error) => {
                let mut status = self.status.lock().await;
                status.state = McpConnectionState::Failed;
                status.last_error = Some(error.to_string());
                Err(error)
            }
        }
    }

    pub async fn reconnect(&self) -> Result<(), McpError> {
        self.status.lock().await.state = McpConnectionState::Reconnecting;
        self.inner.close().await;
        self.connect().await
    }

    pub async fn close(&self) {
        self.inner.close().await;
        self.cache.lock().await.clear();
        self.status.lock().await.state = McpConnectionState::Closed;
    }

    pub async fn status(&self) -> McpConnectionStatus {
        self.status.lock().await.clone()
    }

    pub async fn refresh_tools(&self) -> Result<McpToolRefreshResult, McpError> {
        let tools = match list_all_tools(&self.inner).await {
            Ok(tools) => tools,
            Err(error) => {
                self.reconnect().await?;
                list_all_tools(&self.inner).await.map_err(|_| error)?
            }
        };
        let mut next = BTreeMap::new();
        for tool in &tools {
            next.insert(tool.name.clone(), (tool.clone(), fingerprint(tool)));
        }
        let mut cache = self.cache.lock().await;
        let added = next
            .iter()
            .filter(|(name, _)| !cache.contains_key(*name))
            .map(|(_, (tool, _))| tool.clone())
            .collect();
        let updated = next
            .iter()
            .filter(|(name, (_, digest))| {
                cache
                    .get(*name)
                    .is_some_and(|(_, previous)| previous != digest)
            })
            .map(|(_, (tool, _))| tool.clone())
            .collect();
        let removed = cache
            .iter()
            .filter(|(name, _)| !next.contains_key(*name))
            .map(|(_, (tool, _))| tool.clone())
            .collect();
        let unchanged = next
            .iter()
            .filter(|(name, (_, digest))| {
                cache
                    .get(*name)
                    .is_some_and(|(_, previous)| previous == digest)
            })
            .map(|(_, (tool, _))| tool.clone())
            .collect();
        *cache = next;
        Ok(McpToolRefreshResult {
            tools,
            added,
            updated,
            removed,
            unchanged,
        })
    }
}

#[async_trait]
impl McpToolClient for ManagedMcpClient {
    async fn list_tools(&self, cursor: Option<&str>) -> Result<McpToolPage, McpError> {
        if self.status().await.state != McpConnectionState::Ready {
            self.connect().await?;
        }
        match self.inner.list_tools(cursor).await {
            Ok(page) => Ok(page),
            Err(error) => {
                self.reconnect().await?;
                self.inner.list_tools(cursor).await.map_err(|_| error)
            }
        }
    }

    async fn call_tool(
        &self,
        name: &str,
        arguments: Option<JsonObject>,
    ) -> Result<JsonValue, McpError> {
        if self.status().await.state != McpConnectionState::Ready {
            self.connect().await?;
        }
        match self.inner.call_tool(name, arguments.clone()).await {
            Ok(value) => Ok(value),
            Err(error) => {
                self.reconnect().await?;
                self.inner
                    .call_tool(name, arguments)
                    .await
                    .map_err(|_| error)
            }
        }
    }
}

fn fingerprint(tool: &McpTool) -> String {
    serde_json::to_string(tool).unwrap_or_default()
}

#[async_trait]
impl McpToolClient for StreamableHttpClient {
    async fn list_tools(&self, cursor: Option<&str>) -> Result<McpToolPage, McpError> {
        if !self.state.lock().await.initialized {
            self.connect().await?;
        }
        let result = self
            .request(
                "tools/list",
                cursor
                    .map(|cursor| json!({"cursor": cursor}))
                    .unwrap_or_else(|| json!({})),
            )
            .await?;
        serde_json::from_value(result).map_err(|error| McpError::Protocol(error.to_string()))
    }

    async fn call_tool(
        &self,
        name: &str,
        arguments: Option<JsonObject>,
    ) -> Result<JsonValue, McpError> {
        if !self.state.lock().await.initialized {
            self.connect().await?;
        }
        self.request(
            "tools/call",
            json!({ "name": name, "arguments": arguments.unwrap_or_default() }),
        )
        .await
    }
}

pub async fn list_all_tools(client: &dyn McpToolClient) -> Result<Vec<McpTool>, McpError> {
    let mut cursor = None;
    let mut tools = Vec::new();
    loop {
        let page = client.list_tools(cursor.as_deref()).await?;
        tools.extend(page.tools);
        cursor = page.next_cursor;
        if cursor.is_none() {
            return Ok(tools);
        }
    }
}

pub fn map_mcp_tool(
    tool: &McpTool,
    runtime: ToolExecutionPolicy,
    name_prefix: &str,
) -> ToolDefinition {
    let name = format!("{}{}", name_prefix, tool.name);
    ToolDefinition {
        tool_id: None,
        name: name.clone(),
        model_name: None,
        description: tool
            .description
            .clone()
            .unwrap_or_else(|| format!("MCP tool {}", tool.name)),
        input_schema: tool.input_schema.clone(),
        result_schema: json!({"type":"object", "additionalProperties":true}),
        execution_policy: runtime,
        timeout_ms: None,
        metadata: Some(
            json!({"mcp":{"toolName":tool.name}})
                .as_object()
                .cloned()
                .unwrap_or_default(),
        ),
    }
}

fn parse_mcp_body(body: &str) -> Result<Value, McpError> {
    if let Ok(value) = serde_json::from_str(body) {
        return Ok(value);
    }
    for line in body.lines() {
        if let Some(data) = line.strip_prefix("data:") {
            if let Ok(value) = serde_json::from_str(data.trim()) {
                return Ok(value);
            }
        }
    }
    Err(McpError::Protocol(
        "MCP response was neither JSON nor SSE JSON".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_json_and_sse_mcp_responses() {
        assert_eq!(
            parse_mcp_body(r#"{"jsonrpc":"2.0","result":{"tools":[]}}"#).expect("json")["result"]
                ["tools"],
            json!([])
        );
        assert_eq!(
            parse_mcp_body("event: message\ndata: {\"result\":{\"tools\":[]}}\n").expect("sse")
                ["result"]["tools"],
            json!([])
        );
    }

    #[test]
    fn maps_mcp_tool_to_mido_definition() {
        let definition = map_mcp_tool(
            &McpTool {
                name: "lookup".into(),
                description: Some("Lookup".into()),
                input_schema: json!({"type":"object"}),
            },
            ToolExecutionPolicy::Server,
            "remote_",
        );
        assert_eq!(definition.name, "remote_lookup");
        assert_eq!(definition.execution_policy, ToolExecutionPolicy::Server);
    }
}
