use async_trait::async_trait;
use futures_util::StreamExt;
use mido_protocol::{JsonObject, JsonSchema, JsonValue, ToolDefinition, ToolExecutionPolicy};
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::{oneshot, Mutex};
use tokio_util::sync::CancellationToken;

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

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct McpResource {
    pub uri: String,
    pub name: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub mime_type: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub annotations: Option<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct McpResourceTemplate {
    pub uri_template: String,
    pub name: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub mime_type: Option<String>,
    #[serde(default)]
    pub annotations: Option<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct McpResourceContents {
    pub uri: String,
    #[serde(default)]
    pub mime_type: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub blob: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct McpResourcePage {
    pub resources: Vec<McpResource>,
    #[serde(rename = "nextCursor", skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct McpResourceTemplatePage {
    #[serde(rename = "resourceTemplates")]
    pub resource_templates: Vec<McpResourceTemplate>,
    #[serde(rename = "nextCursor", skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct McpPromptArgument {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub required: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct McpPrompt {
    pub name: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub arguments: Option<Vec<McpPromptArgument>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct McpPromptPage {
    pub prompts: Vec<McpPrompt>,
    #[serde(rename = "nextCursor", skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct McpPromptMessage {
    pub role: String,
    pub content: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct McpPromptResult {
    #[serde(default)]
    pub description: Option<String>,
    pub messages: Vec<McpPromptMessage>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct McpCompletionResult {
    pub completion: McpCompletionValues,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct McpCompletionValues {
    pub values: Vec<String>,
    #[serde(default)]
    pub total: Option<u32>,
    #[serde(default)]
    pub has_more: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct McpCompletionArgument {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type")]
pub enum McpCompletionReference {
    #[serde(rename = "ref/prompt")]
    Prompt { name: String },
    #[serde(rename = "ref/resource")]
    Resource { uri: String },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct McpNotification {
    pub method: String,
    #[serde(default)]
    pub params: Option<Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct McpTransportMetrics {
    pub sent_requests: u64,
    pub received_notifications: u64,
    pub last_request_id: Option<u64>,
    pub child_exit: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum McpTaskStatus {
    Working,
    InputRequired,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct McpTask {
    pub task_id: String,
    pub status: McpTaskStatus,
    #[serde(default)]
    pub status_message: Option<String>,
    #[serde(default)]
    pub poll_interval: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct McpTaskPage {
    pub tasks: Vec<McpTask>,
    #[serde(rename = "nextCursor", skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct McpElicitationRequest {
    pub message: String,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub requested_schema: Option<Value>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub elicitation_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct McpElicitationResult {
    pub action: String,
    #[serde(default)]
    pub content: Option<JsonObject>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct McpProgressNotification {
    pub progress: f64,
    #[serde(default)]
    pub total: Option<f64>,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct McpServerCapabilities {
    #[serde(default)]
    pub tools: Option<Value>,
    #[serde(default)]
    pub resources: Option<Value>,
    #[serde(default)]
    pub prompts: Option<Value>,
    #[serde(default)]
    pub completion: Option<Value>,
    #[serde(default)]
    pub elicitation: Option<Value>,
    #[serde(default)]
    pub logging: Option<Value>,
    #[serde(default)]
    pub roots: Option<Value>,
    #[serde(default)]
    pub sampling: Option<Value>,
    #[serde(default)]
    pub tasks: Option<Value>,
}

impl McpServerCapabilities {
    pub fn supports(&self, capability: &str) -> bool {
        match capability {
            "tools" => self.tools.is_some(),
            "resources" => self.resources.is_some(),
            "prompts" => self.prompts.is_some(),
            "completion" => self.completion.is_some(),
            "elicitation" => self.elicitation.is_some(),
            "logging" => self.logging.is_some(),
            "roots" => self.roots.is_some(),
            "sampling" => self.sampling.is_some(),
            "tasks" => self.tasks.is_some(),
            _ => false,
        }
    }
}

pub type McpElicitationHandler = Arc<
    dyn Fn(
            McpElicitationRequest,
        ) -> Pin<Box<dyn Future<Output = Result<McpElicitationResult, McpError>> + Send>>
        + Send
        + Sync,
>;

pub type McpNotificationHandler = Arc<dyn Fn(McpNotification) + Send + Sync>;

#[derive(Clone, Default)]
pub struct McpRequestOptions {
    pub cancellation: Option<CancellationToken>,
    pub timeout: Option<Duration>,
    pub on_progress: Option<Arc<dyn Fn(McpProgressNotification) + Send + Sync>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum McpConnectionState {
    Idle,
    Connecting,
    Ready,
    Reconnecting,
    Closed,
    Failed,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct McpConnectionStatus {
    pub state: McpConnectionState,
    pub url: String,
    pub last_error: Option<String>,
    #[serde(default)]
    pub capabilities: Option<McpServerCapabilities>,
    #[serde(default)]
    pub metrics: McpTransportMetrics,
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
    #[error("MCP JSON-RPC error {code}: {message}")]
    JsonRpc {
        code: i64,
        message: String,
        data: Option<Value>,
    },
    #[error("MCP capability is unsupported: {0}")]
    Unsupported(String),
    #[error("MCP server does not advertise capability: {0}")]
    CapabilityUnavailable(String),
    #[error("MCP request cancelled")]
    Cancelled,
}

#[async_trait]
pub trait McpToolClient: Send + Sync {
    async fn list_tools(&self, cursor: Option<&str>) -> Result<McpToolPage, McpError>;
    async fn call_tool(
        &self,
        name: &str,
        arguments: Option<JsonObject>,
    ) -> Result<JsonValue, McpError>;

    async fn call_tool_with_options(
        &self,
        name: &str,
        arguments: Option<JsonObject>,
        _options: McpRequestOptions,
    ) -> Result<JsonValue, McpError> {
        self.call_tool(name, arguments).await
    }

    async fn list_resources(&self, _cursor: Option<&str>) -> Result<McpResourcePage, McpError> {
        Err(McpError::Unsupported("resources".into()))
    }

    async fn list_resource_templates(
        &self,
        _cursor: Option<&str>,
    ) -> Result<McpResourceTemplatePage, McpError> {
        Err(McpError::Unsupported("resource templates".into()))
    }

    async fn read_resource(&self, _uri: &str) -> Result<Vec<McpResourceContents>, McpError> {
        Err(McpError::Unsupported("resource read".into()))
    }

    async fn subscribe_resource(&self, _uri: &str) -> Result<(), McpError> {
        Err(McpError::Unsupported("resource subscribe".into()))
    }

    async fn unsubscribe_resource(&self, _uri: &str) -> Result<(), McpError> {
        Err(McpError::Unsupported("resource unsubscribe".into()))
    }

    async fn list_prompts(&self, _cursor: Option<&str>) -> Result<McpPromptPage, McpError> {
        Err(McpError::Unsupported("prompts".into()))
    }

    async fn get_prompt(
        &self,
        _name: &str,
        _arguments: Option<JsonObject>,
    ) -> Result<McpPromptResult, McpError> {
        Err(McpError::Unsupported("prompt get".into()))
    }

    async fn complete_prompt(
        &self,
        _reference: McpCompletionReference,
        _argument: McpCompletionArgument,
    ) -> Result<McpCompletionResult, McpError> {
        Err(McpError::Unsupported("prompt completion".into()))
    }

    async fn list_tasks(&self, _cursor: Option<&str>) -> Result<McpTaskPage, McpError> {
        Err(McpError::Unsupported("tasks".into()))
    }

    async fn get_task(&self, _task_id: &str) -> Result<McpTask, McpError> {
        Err(McpError::Unsupported("tasks".into()))
    }

    async fn get_task_result(&self, _task_id: &str) -> Result<JsonValue, McpError> {
        Err(McpError::Unsupported("tasks".into()))
    }

    async fn cancel_task(&self, _task_id: &str) -> Result<McpTask, McpError> {
        Err(McpError::Unsupported("tasks".into()))
    }
}

#[derive(Clone)]
pub struct StreamableHttpClient {
    client: reqwest::Client,
    url: String,
    client_name: String,
    client_version: String,
    state: Arc<Mutex<ConnectionState>>,
    elicitation_handler: Option<McpElicitationHandler>,
    notification_handler: Option<McpNotificationHandler>,
}

#[derive(Default)]
struct ConnectionState {
    initialized: bool,
    session_id: Option<String>,
    request_id: u64,
    capabilities: Option<McpServerCapabilities>,
    metrics: McpTransportMetrics,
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
            elicitation_handler: None,
            notification_handler: None,
        }
    }

    pub fn with_elicitation_handler(mut self, handler: McpElicitationHandler) -> Self {
        self.elicitation_handler = Some(handler);
        self
    }

    pub fn with_notification_handler(mut self, handler: McpNotificationHandler) -> Self {
        self.notification_handler = Some(handler);
        self
    }

    pub async fn capabilities(&self) -> Option<McpServerCapabilities> {
        self.state.lock().await.capabilities.clone()
    }

    pub async fn metrics(&self) -> McpTransportMetrics {
        self.state.lock().await.metrics.clone()
    }

    async fn ensure_capability(&self, capability: &str) -> Result<(), McpError> {
        if let Some(capabilities) = self.capabilities().await {
            if !capabilities.supports(capability) {
                return Err(McpError::CapabilityUnavailable(capability.into()));
            }
        }
        Ok(())
    }

    pub async fn connect(&self) -> Result<(), McpError> {
        let result = self
            .request(
                "initialize",
                json!({
                    "protocolVersion": "2025-06-18",
                    "capabilities": {"elicitation": {"form": {}}},
                    "clientInfo": { "name": self.client_name, "version": self.client_version }
                }),
            )
            .await?;
        if result.get("serverInfo").is_none() {
            return Err(McpError::Protocol(
                "initialize response missing serverInfo".into(),
            ));
        }
        let capabilities = result
            .get("capabilities")
            .cloned()
            .and_then(|value| serde_json::from_value(value).ok());
        self.state.lock().await.capabilities = capabilities;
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
        self.request_with_options(method, params, McpRequestOptions::default())
            .await
    }

    async fn request_with_options(
        &self,
        method: &str,
        params: Value,
        options: McpRequestOptions,
    ) -> Result<Value, McpError> {
        let id = {
            let mut state = self.state.lock().await;
            state.request_id += 1;
            state.metrics.sent_requests += 1;
            state.metrics.last_request_id = Some(state.request_id);
            state.request_id
        };
        let params = add_progress_token(params, id, options.on_progress.is_some());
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
        let request = self
            .client
            .post(&self.url)
            .headers(headers)
            .json(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
            .send();
        let response = if let Some(cancellation) = options.cancellation.clone() {
            tokio::select! {
                _ = cancellation.cancelled() => {
                    let _ = self.send_cancelled(id).await;
                    return Err(McpError::Cancelled);
                },
                response = request => response.map_err(|error| McpError::Request(error.to_string()))?,
            }
        } else if let Some(timeout) = options.timeout {
            tokio::time::timeout(timeout, request)
                .await
                .map_err(|_| McpError::Request("MCP request timed out".into()))?
                .map_err(|error| McpError::Request(error.to_string()))?
        } else {
            request
                .await
                .map_err(|error| McpError::Request(error.to_string()))?
        };
        let session_id = response
            .headers()
            .get("mcp-session-id")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        if let Some(session_id) = session_id {
            self.state.lock().await.session_id = Some(session_id);
        }
        let stream = response.bytes_stream();
        tokio::pin!(stream);
        let mut body = Vec::new();
        let mut line_buffer = String::new();
        let mut response_value = None;
        loop {
            let chunk = if let Some(cancellation) = options.cancellation.clone() {
                tokio::select! {
                    _ = cancellation.cancelled() => {
                        let _ = self.send_cancelled(id).await;
                        return Err(McpError::Cancelled);
                    }
                    chunk = stream.next() => chunk,
                }
            } else {
                stream.next().await
            };
            let Some(chunk) = chunk else { break };
            let chunk = chunk.map_err(|error| McpError::Request(error.to_string()))?;
            body.extend_from_slice(&chunk);
            line_buffer.push_str(&String::from_utf8_lossy(&chunk));
            while let Some(index) = line_buffer.find('\n') {
                let line = line_buffer[..index].trim_end_matches('\r').to_owned();
                line_buffer.drain(..=index);
                if let Some(value) = parse_mcp_line(&line) {
                    if value.get("method") == Some(&Value::String("notifications/progress".into()))
                    {
                        dispatch_progress(&value, options.on_progress.as_ref());
                        continue;
                    }
                    if value.get("method") == Some(&Value::String("elicitation/create".into())) {
                        self.handle_http_elicitation(&value).await?;
                        continue;
                    }
                    if let Some(method) = value.get("method").and_then(Value::as_str) {
                        self.dispatch_notification(method, value.get("params").cloned());
                        continue;
                    }
                    if value.get("id") == Some(&json!(id)) {
                        response_value = Some(value);
                    }
                }
            }
        }
        if !line_buffer.trim().is_empty() {
            if let Some(value) = parse_mcp_line(line_buffer.trim()) {
                if value.get("method") == Some(&Value::String("notifications/progress".into())) {
                    dispatch_progress(&value, options.on_progress.as_ref());
                } else if value.get("method") == Some(&Value::String("elicitation/create".into())) {
                    self.handle_http_elicitation(&value).await?;
                } else if let Some(method) = value.get("method").and_then(Value::as_str) {
                    self.dispatch_notification(method, value.get("params").cloned());
                } else if value.get("id") == Some(&json!(id)) {
                    response_value = Some(value);
                }
            }
        }
        let value = response_value
            .or_else(|| parse_mcp_body(&String::from_utf8_lossy(&body)).ok())
            .ok_or_else(|| {
                McpError::Protocol(
                    "MCP response did not contain a matching JSON-RPC response".into(),
                )
            })?;
        if let Some(error) = value.get("error") {
            return Err(parse_jsonrpc_error(error));
        }
        Ok(value.get("result").cloned().unwrap_or(value))
    }

    async fn handle_http_elicitation(&self, message: &Value) -> Result<(), McpError> {
        let Some(handler) = &self.elicitation_handler else {
            return self
                .send_jsonrpc_response(
                    message.get("id").cloned().unwrap_or(Value::Null),
                    json!({"action":"decline"}),
                )
                .await;
        };
        let params = message.get("params").cloned().unwrap_or_else(|| json!({}));
        let request = serde_json::from_value::<McpElicitationRequest>(params)
            .map_err(|error| McpError::Protocol(error.to_string()))?;
        let result = handler(request).await?;
        self.send_jsonrpc_response(
            message.get("id").cloned().unwrap_or(Value::Null),
            serde_json::to_value(result).map_err(|error| McpError::Protocol(error.to_string()))?,
        )
        .await
    }

    async fn send_jsonrpc_response(&self, id: Value, result: Value) -> Result<(), McpError> {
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
        self.client
            .post(&self.url)
            .headers(headers)
            .json(&json!({"jsonrpc":"2.0","id":id,"result":result}))
            .send()
            .await
            .map_err(|error| McpError::Request(error.to_string()))?
            .error_for_status()
            .map_err(|error| McpError::Request(error.to_string()))?;
        Ok(())
    }

    fn dispatch_notification(&self, method: &str, params: Option<Value>) {
        if let Some(handler) = &self.notification_handler {
            handler(McpNotification {
                method: method.to_owned(),
                params,
            });
        }
    }

    async fn send_cancelled(&self, id: u64) -> Result<(), McpError> {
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
        self.client
            .post(&self.url)
            .headers(headers)
            .json(&json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":id,"reason":"cancelled"}}))
            .send()
            .await
            .map_err(|error| McpError::Request(error.to_string()))?
            .error_for_status()
            .map_err(|error| McpError::Request(error.to_string()))?;
        Ok(())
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
                capabilities: None,
                metrics: McpTransportMetrics::default(),
            })),
        }
    }

    pub async fn connect(&self) -> Result<(), McpError> {
        self.status.lock().await.state = McpConnectionState::Connecting;
        match self.inner.connect().await {
            Ok(()) => {
                let mut status = self.status.lock().await;
                status.state = McpConnectionState::Ready;
                status.capabilities = self.inner.capabilities().await;
                status.metrics = self.inner.metrics().await;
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

    async fn call_tool_with_options(
        &self,
        name: &str,
        arguments: Option<JsonObject>,
        options: McpRequestOptions,
    ) -> Result<JsonValue, McpError> {
        if self.status().await.state != McpConnectionState::Ready {
            self.connect().await?;
        }
        match self
            .inner
            .call_tool_with_options(name, arguments.clone(), options.clone())
            .await
        {
            Ok(value) => Ok(value),
            Err(error) => {
                if matches!(error, McpError::Cancelled) {
                    return Err(error);
                }
                self.reconnect().await?;
                self.inner
                    .call_tool_with_options(name, arguments, options)
                    .await
                    .map_err(|_| error)
            }
        }
    }

    async fn list_resources(&self, cursor: Option<&str>) -> Result<McpResourcePage, McpError> {
        if self.status().await.state != McpConnectionState::Ready {
            self.connect().await?;
        }
        self.inner.list_resources(cursor).await
    }

    async fn list_resource_templates(
        &self,
        cursor: Option<&str>,
    ) -> Result<McpResourceTemplatePage, McpError> {
        if self.status().await.state != McpConnectionState::Ready {
            self.connect().await?;
        }
        self.inner.list_resource_templates(cursor).await
    }

    async fn read_resource(&self, uri: &str) -> Result<Vec<McpResourceContents>, McpError> {
        if self.status().await.state != McpConnectionState::Ready {
            self.connect().await?;
        }
        self.inner.read_resource(uri).await
    }

    async fn subscribe_resource(&self, uri: &str) -> Result<(), McpError> {
        if self.status().await.state != McpConnectionState::Ready {
            self.connect().await?;
        }
        self.inner.subscribe_resource(uri).await
    }

    async fn unsubscribe_resource(&self, uri: &str) -> Result<(), McpError> {
        if self.status().await.state != McpConnectionState::Ready {
            self.connect().await?;
        }
        self.inner.unsubscribe_resource(uri).await
    }

    async fn list_prompts(&self, cursor: Option<&str>) -> Result<McpPromptPage, McpError> {
        if self.status().await.state != McpConnectionState::Ready {
            self.connect().await?;
        }
        self.inner.list_prompts(cursor).await
    }

    async fn get_prompt(
        &self,
        name: &str,
        arguments: Option<JsonObject>,
    ) -> Result<McpPromptResult, McpError> {
        if self.status().await.state != McpConnectionState::Ready {
            self.connect().await?;
        }
        self.inner.get_prompt(name, arguments).await
    }

    async fn complete_prompt(
        &self,
        reference: McpCompletionReference,
        argument: McpCompletionArgument,
    ) -> Result<McpCompletionResult, McpError> {
        if self.status().await.state != McpConnectionState::Ready {
            self.connect().await?;
        }
        self.inner.complete_prompt(reference, argument).await
    }

    async fn list_tasks(&self, cursor: Option<&str>) -> Result<McpTaskPage, McpError> {
        if self.status().await.state != McpConnectionState::Ready {
            self.connect().await?;
        }
        self.inner.list_tasks(cursor).await
    }

    async fn get_task(&self, task_id: &str) -> Result<McpTask, McpError> {
        if self.status().await.state != McpConnectionState::Ready {
            self.connect().await?;
        }
        self.inner.get_task(task_id).await
    }

    async fn get_task_result(&self, task_id: &str) -> Result<JsonValue, McpError> {
        if self.status().await.state != McpConnectionState::Ready {
            self.connect().await?;
        }
        self.inner.get_task_result(task_id).await
    }

    async fn cancel_task(&self, task_id: &str) -> Result<McpTask, McpError> {
        if self.status().await.state != McpConnectionState::Ready {
            self.connect().await?;
        }
        self.inner.cancel_task(task_id).await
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
        self.ensure_capability("tools").await?;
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
        self.ensure_capability("tools").await?;
        self.request(
            "tools/call",
            json!({ "name": name, "arguments": arguments.unwrap_or_default() }),
        )
        .await
    }

    async fn call_tool_with_options(
        &self,
        name: &str,
        arguments: Option<JsonObject>,
        options: McpRequestOptions,
    ) -> Result<JsonValue, McpError> {
        if !self.state.lock().await.initialized {
            self.connect().await?;
        }
        self.ensure_capability("tools").await?;
        self.request_with_options(
            "tools/call",
            json!({ "name": name, "arguments": arguments.unwrap_or_default() }),
            options,
        )
        .await
    }

    async fn list_resources(&self, cursor: Option<&str>) -> Result<McpResourcePage, McpError> {
        if !self.state.lock().await.initialized {
            self.connect().await?;
        }
        self.ensure_capability("resources").await?;
        let result = self
            .request(
                "resources/list",
                cursor
                    .map(|cursor| json!({"cursor": cursor}))
                    .unwrap_or_else(|| json!({})),
            )
            .await?;
        serde_json::from_value(result).map_err(|error| McpError::Protocol(error.to_string()))
    }

    async fn list_resource_templates(
        &self,
        cursor: Option<&str>,
    ) -> Result<McpResourceTemplatePage, McpError> {
        if !self.state.lock().await.initialized {
            self.connect().await?;
        }
        self.ensure_capability("resources").await?;
        let result = self
            .request(
                "resources/templates/list",
                cursor
                    .map(|cursor| json!({"cursor": cursor}))
                    .unwrap_or_else(|| json!({})),
            )
            .await?;
        serde_json::from_value(result).map_err(|error| McpError::Protocol(error.to_string()))
    }

    async fn read_resource(&self, uri: &str) -> Result<Vec<McpResourceContents>, McpError> {
        if !self.state.lock().await.initialized {
            self.connect().await?;
        }
        self.ensure_capability("resources").await?;
        let result = self
            .request("resources/read", json!({ "uri": uri }))
            .await?;
        result
            .get("contents")
            .cloned()
            .ok_or_else(|| McpError::Protocol("resources/read result missing contents".into()))
            .and_then(|contents| {
                serde_json::from_value(contents)
                    .map_err(|error| McpError::Protocol(error.to_string()))
            })
    }

    async fn subscribe_resource(&self, uri: &str) -> Result<(), McpError> {
        if !self.state.lock().await.initialized {
            self.connect().await?;
        }
        self.ensure_capability("resources").await?;
        self.request("resources/subscribe", json!({"uri": uri}))
            .await
            .map(|_| ())
    }

    async fn unsubscribe_resource(&self, uri: &str) -> Result<(), McpError> {
        if !self.state.lock().await.initialized {
            self.connect().await?;
        }
        self.ensure_capability("resources").await?;
        self.request("resources/unsubscribe", json!({"uri": uri}))
            .await
            .map(|_| ())
    }

    async fn list_prompts(&self, cursor: Option<&str>) -> Result<McpPromptPage, McpError> {
        if !self.state.lock().await.initialized {
            self.connect().await?;
        }
        self.ensure_capability("prompts").await?;
        let result = self
            .request(
                "prompts/list",
                cursor
                    .map(|cursor| json!({"cursor": cursor}))
                    .unwrap_or_else(|| json!({})),
            )
            .await?;
        serde_json::from_value(result).map_err(|error| McpError::Protocol(error.to_string()))
    }

    async fn get_prompt(
        &self,
        name: &str,
        arguments: Option<JsonObject>,
    ) -> Result<McpPromptResult, McpError> {
        if !self.state.lock().await.initialized {
            self.connect().await?;
        }
        self.ensure_capability("prompts").await?;
        let result = self
            .request(
                "prompts/get",
                json!({ "name": name, "arguments": arguments.unwrap_or_default() }),
            )
            .await?;
        serde_json::from_value(result).map_err(|error| McpError::Protocol(error.to_string()))
    }

    async fn complete_prompt(
        &self,
        reference: McpCompletionReference,
        argument: McpCompletionArgument,
    ) -> Result<McpCompletionResult, McpError> {
        if !self.state.lock().await.initialized {
            self.connect().await?;
        }
        self.ensure_capability("completion").await?;
        let result = self
            .request(
                "completion/complete",
                json!({"ref": reference, "argument": argument}),
            )
            .await?;
        serde_json::from_value(result).map_err(|error| McpError::Protocol(error.to_string()))
    }

    async fn list_tasks(&self, cursor: Option<&str>) -> Result<McpTaskPage, McpError> {
        if !self.state.lock().await.initialized {
            self.connect().await?;
        }
        self.ensure_capability("tasks").await?;
        let result = self
            .request(
                "tasks/list",
                cursor
                    .map(|value| json!({"cursor": value}))
                    .unwrap_or_else(|| json!({})),
            )
            .await?;
        serde_json::from_value(result).map_err(|error| McpError::Protocol(error.to_string()))
    }

    async fn get_task(&self, task_id: &str) -> Result<McpTask, McpError> {
        if !self.state.lock().await.initialized {
            self.connect().await?;
        }
        self.ensure_capability("tasks").await?;
        let result = self
            .request("tasks/get", json!({"taskId": task_id}))
            .await?;
        serde_json::from_value(result).map_err(|error| McpError::Protocol(error.to_string()))
    }

    async fn get_task_result(&self, task_id: &str) -> Result<JsonValue, McpError> {
        if !self.state.lock().await.initialized {
            self.connect().await?;
        }
        self.ensure_capability("tasks").await?;
        self.request("tasks/result", json!({"taskId": task_id}))
            .await
    }

    async fn cancel_task(&self, task_id: &str) -> Result<McpTask, McpError> {
        if !self.state.lock().await.initialized {
            self.connect().await?;
        }
        self.ensure_capability("tasks").await?;
        let result = self
            .request("tasks/cancel", json!({"taskId": task_id}))
            .await?;
        serde_json::from_value(result).map_err(|error| McpError::Protocol(error.to_string()))
    }
}

pub struct StdioMcpClient {
    client_name: String,
    client_version: String,
    child: Arc<Mutex<Option<Child>>>,
    stdin: Arc<Mutex<ChildStdin>>,
    request_id: Arc<Mutex<u64>>,
    pending: Arc<Mutex<HashMap<u64, PendingStdioRequest>>>,
    initialized: Arc<Mutex<bool>>,
    metrics: Arc<Mutex<McpTransportMetrics>>,
}

struct PendingStdioRequest {
    sender: oneshot::Sender<Result<Value, McpError>>,
    on_progress: Option<Arc<dyn Fn(McpProgressNotification) + Send + Sync>>,
}

impl StdioMcpClient {
    pub async fn new(
        command: impl Into<String>,
        args: Vec<String>,
        client_name: impl Into<String>,
        client_version: impl Into<String>,
    ) -> Result<Self, McpError> {
        Self::with_options(
            command,
            args,
            client_name,
            client_version,
            None,
            None,
            None,
            None,
        )
        .await
    }

    pub async fn with_options(
        command: impl Into<String>,
        args: Vec<String>,
        client_name: impl Into<String>,
        client_version: impl Into<String>,
        env: Option<BTreeMap<String, String>>,
        cwd: Option<String>,
        elicitation_handler: Option<McpElicitationHandler>,
        notification_handler: Option<McpNotificationHandler>,
    ) -> Result<Self, McpError> {
        let command = command.into();
        let mut process = Command::new(&command);
        process
            .args(&args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        if let Some(envs) = &env {
            process.envs(envs);
        }
        if let Some(directory) = &cwd {
            process.current_dir(directory);
        }
        let mut child = process
            .spawn()
            .map_err(|error| McpError::Request(error.to_string()))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| McpError::Request("stdio child stdin unavailable".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| McpError::Request("stdio child stdout unavailable".into()))?;
        if let Some(stderr) = child.stderr.take() {
            tokio::spawn(async move {
                let mut reader = BufReader::new(stderr);
                let mut line = String::new();
                while reader.read_line(&mut line).await.unwrap_or(0) > 0 {
                    line.clear();
                }
            });
        }
        let stdin = Arc::new(Mutex::new(stdin));
        let pending = Arc::new(Mutex::new(HashMap::new()));
        let metrics = Arc::new(Mutex::new(McpTransportMetrics::default()));
        tokio::spawn(run_stdio_reader(
            BufReader::new(stdout),
            Arc::clone(&pending),
            Arc::clone(&stdin),
            Arc::clone(&metrics),
            elicitation_handler.clone(),
            notification_handler.clone(),
        ));
        Ok(Self {
            client_name: client_name.into(),
            client_version: client_version.into(),
            child: Arc::new(Mutex::new(Some(child))),
            stdin,
            request_id: Arc::new(Mutex::new(0)),
            pending,
            initialized: Arc::new(Mutex::new(false)),
            metrics,
        })
    }

    pub async fn connect(&self) -> Result<(), McpError> {
        if *self.initialized.lock().await {
            return Ok(());
        }
        self.request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {"elicitation": {"form": {}}},
                "clientInfo": {"name": self.client_name, "version": self.client_version}
            }),
            McpRequestOptions::default(),
        )
        .await?;
        *self.initialized.lock().await = true;
        self.send_notification("notifications/initialized", json!({}))
            .await
    }

    pub async fn close(&self) {
        *self.initialized.lock().await = false;
        if let Some(mut child) = self.child.lock().await.take() {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
    }

    pub async fn metrics(&self) -> McpTransportMetrics {
        self.metrics.lock().await.clone()
    }

    async fn send_notification(&self, method: &str, params: Value) -> Result<(), McpError> {
        self.send_line(json!({"jsonrpc":"2.0","method":method,"params":params}))
            .await
    }

    async fn send_line(&self, value: Value) -> Result<(), McpError> {
        send_stdio_line(&self.stdin, value).await
    }

    async fn request(
        &self,
        method: &str,
        params: Value,
        options: McpRequestOptions,
    ) -> Result<Value, McpError> {
        let id = {
            let mut next = self.request_id.lock().await;
            *next += 1;
            let mut metrics = self.metrics.lock().await;
            metrics.sent_requests += 1;
            metrics.last_request_id = Some(*next);
            *next
        };
        let (sender, receiver) = oneshot::channel();
        self.pending.lock().await.insert(
            id,
            PendingStdioRequest {
                sender,
                on_progress: options.on_progress.clone(),
            },
        );
        let params = add_progress_token(params, id, options.on_progress.is_some());
        self.send_line(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
            .await
            .map_err(|error| {
                let _ = self.pending.try_lock().map(|mut pending| {
                    pending.remove(&id);
                });
                error
            })?;
        let result = if let Some(cancellation) = options.cancellation {
            tokio::select! {
                _ = cancellation.cancelled() => {
                    let _ = self.send_notification("notifications/cancelled", json!({"requestId":id,"reason":"cancelled"})).await;
                    self.pending.lock().await.remove(&id);
                    Err(McpError::Cancelled)
                }
                result = receiver => result.map_err(|_| McpError::Request("MCP stdio server exited".into()))?,
            }
        } else if let Some(timeout) = options.timeout {
            tokio::time::timeout(timeout, receiver)
                .await
                .map_err(|_| McpError::Request("MCP request timed out".into()))?
                .map_err(|_| McpError::Request("MCP stdio server exited".into()))?
        } else {
            receiver
                .await
                .map_err(|_| McpError::Request("MCP stdio server exited".into()))?
        };
        result
    }
}

#[async_trait]
impl McpToolClient for StdioMcpClient {
    async fn list_tools(&self, cursor: Option<&str>) -> Result<McpToolPage, McpError> {
        self.connect().await?;
        let result = self
            .request(
                "tools/list",
                cursor
                    .map(|value| json!({"cursor": value}))
                    .unwrap_or_else(|| json!({})),
                McpRequestOptions::default(),
            )
            .await?;
        serde_json::from_value(result).map_err(|error| McpError::Protocol(error.to_string()))
    }

    async fn call_tool(
        &self,
        name: &str,
        arguments: Option<JsonObject>,
    ) -> Result<JsonValue, McpError> {
        self.call_tool_with_options(name, arguments, McpRequestOptions::default())
            .await
    }

    async fn call_tool_with_options(
        &self,
        name: &str,
        arguments: Option<JsonObject>,
        options: McpRequestOptions,
    ) -> Result<JsonValue, McpError> {
        self.connect().await?;
        self.request(
            "tools/call",
            json!({"name":name,"arguments":arguments.unwrap_or_default()}),
            options,
        )
        .await
    }

    async fn list_resources(&self, cursor: Option<&str>) -> Result<McpResourcePage, McpError> {
        self.connect().await?;
        let result = self
            .request(
                "resources/list",
                cursor
                    .map(|value| json!({"cursor": value}))
                    .unwrap_or_else(|| json!({})),
                McpRequestOptions::default(),
            )
            .await?;
        serde_json::from_value(result).map_err(|error| McpError::Protocol(error.to_string()))
    }

    async fn list_resource_templates(
        &self,
        cursor: Option<&str>,
    ) -> Result<McpResourceTemplatePage, McpError> {
        self.connect().await?;
        let result = self
            .request(
                "resources/templates/list",
                cursor
                    .map(|value| json!({"cursor": value}))
                    .unwrap_or_else(|| json!({})),
                McpRequestOptions::default(),
            )
            .await?;
        serde_json::from_value(result).map_err(|error| McpError::Protocol(error.to_string()))
    }

    async fn read_resource(&self, uri: &str) -> Result<Vec<McpResourceContents>, McpError> {
        self.connect().await?;
        let result = self
            .request(
                "resources/read",
                json!({"uri":uri}),
                McpRequestOptions::default(),
            )
            .await?;
        serde_json::from_value(result.get("contents").cloned().unwrap_or_default())
            .map_err(|error| McpError::Protocol(error.to_string()))
    }

    async fn subscribe_resource(&self, uri: &str) -> Result<(), McpError> {
        self.connect().await?;
        self.request(
            "resources/subscribe",
            json!({"uri": uri}),
            McpRequestOptions::default(),
        )
        .await
        .map(|_| ())
    }

    async fn unsubscribe_resource(&self, uri: &str) -> Result<(), McpError> {
        self.connect().await?;
        self.request(
            "resources/unsubscribe",
            json!({"uri": uri}),
            McpRequestOptions::default(),
        )
        .await
        .map(|_| ())
    }

    async fn list_prompts(&self, cursor: Option<&str>) -> Result<McpPromptPage, McpError> {
        self.connect().await?;
        let result = self
            .request(
                "prompts/list",
                cursor
                    .map(|value| json!({"cursor": value}))
                    .unwrap_or_else(|| json!({})),
                McpRequestOptions::default(),
            )
            .await?;
        serde_json::from_value(result).map_err(|error| McpError::Protocol(error.to_string()))
    }

    async fn get_prompt(
        &self,
        name: &str,
        arguments: Option<JsonObject>,
    ) -> Result<McpPromptResult, McpError> {
        self.connect().await?;
        let result = self
            .request(
                "prompts/get",
                json!({"name":name,"arguments":arguments.unwrap_or_default()}),
                McpRequestOptions::default(),
            )
            .await?;
        serde_json::from_value(result).map_err(|error| McpError::Protocol(error.to_string()))
    }

    async fn complete_prompt(
        &self,
        reference: McpCompletionReference,
        argument: McpCompletionArgument,
    ) -> Result<McpCompletionResult, McpError> {
        self.connect().await?;
        let result = self
            .request(
                "completion/complete",
                json!({"ref": reference, "argument": argument}),
                McpRequestOptions::default(),
            )
            .await?;
        serde_json::from_value(result).map_err(|error| McpError::Protocol(error.to_string()))
    }

    async fn list_tasks(&self, cursor: Option<&str>) -> Result<McpTaskPage, McpError> {
        self.connect().await?;
        let result = self
            .request(
                "tasks/list",
                cursor
                    .map(|value| json!({"cursor": value}))
                    .unwrap_or_else(|| json!({})),
                McpRequestOptions::default(),
            )
            .await?;
        serde_json::from_value(result).map_err(|error| McpError::Protocol(error.to_string()))
    }

    async fn get_task(&self, task_id: &str) -> Result<McpTask, McpError> {
        self.connect().await?;
        let result = self
            .request(
                "tasks/get",
                json!({"taskId": task_id}),
                McpRequestOptions::default(),
            )
            .await?;
        serde_json::from_value(result).map_err(|error| McpError::Protocol(error.to_string()))
    }

    async fn get_task_result(&self, task_id: &str) -> Result<JsonValue, McpError> {
        self.connect().await?;
        self.request(
            "tasks/result",
            json!({"taskId": task_id}),
            McpRequestOptions::default(),
        )
        .await
    }

    async fn cancel_task(&self, task_id: &str) -> Result<McpTask, McpError> {
        self.connect().await?;
        let result = self
            .request(
                "tasks/cancel",
                json!({"taskId": task_id}),
                McpRequestOptions::default(),
            )
            .await?;
        serde_json::from_value(result).map_err(|error| McpError::Protocol(error.to_string()))
    }
}

async fn run_stdio_reader(
    mut reader: BufReader<ChildStdout>,
    pending: Arc<Mutex<HashMap<u64, PendingStdioRequest>>>,
    stdin: Arc<Mutex<ChildStdin>>,
    metrics: Arc<Mutex<McpTransportMetrics>>,
    elicitation_handler: Option<McpElicitationHandler>,
    notification_handler: Option<McpNotificationHandler>,
) {
    let mut line = String::new();
    loop {
        line.clear();
        let count = match reader.read_line(&mut line).await {
            Ok(count) => count,
            Err(error) => {
                metrics.lock().await.child_exit = Some(error.to_string());
                fail_pending_stdio_requests(&pending, McpError::Request(error.to_string())).await;
                return;
            }
        };
        if count == 0 {
            metrics.lock().await.child_exit = Some("MCP stdio server exited".into());
            fail_pending_stdio_requests(
                &pending,
                McpError::Request("MCP stdio server exited".into()),
            )
            .await;
            return;
        }
        let message: Value = match serde_json::from_str(line.trim()) {
            Ok(message) => message,
            Err(error) => {
                fail_pending_stdio_requests(&pending, McpError::Protocol(error.to_string())).await;
                return;
            }
        };
        if message.get("method") == Some(&Value::String("notifications/progress".into())) {
            let token = message
                .get("params")
                .and_then(|params| params.get("progressToken"))
                .and_then(Value::as_u64);
            if let Some(token) = token {
                if let Some(pending_request) = pending.lock().await.get(&token) {
                    if let Some(callback) = &pending_request.on_progress {
                        if let Some(params) = message.get("params") {
                            if let Ok(progress) =
                                serde_json::from_value::<McpProgressNotification>(params.clone())
                            {
                                callback(progress);
                            }
                        }
                    }
                }
            }
            continue;
        }
        if message.get("method") == Some(&Value::String("elicitation/create".into())) {
            let id = message.get("id").cloned().unwrap_or(Value::Null);
            let request = message.get("params").cloned().unwrap_or_else(|| json!({}));
            let request = match serde_json::from_value::<McpElicitationRequest>(request) {
                Ok(request) => request,
                Err(error) => {
                    let _ = send_stdio_line(&stdin, json!({"jsonrpc":"2.0","id":id,"error":{"code":-32602,"message":error.to_string()}})).await;
                    continue;
                }
            };
            let result = if let Some(handler) = &elicitation_handler {
                handler(request).await.unwrap_or(McpElicitationResult {
                    action: "cancel".into(),
                    content: None,
                })
            } else {
                McpElicitationResult {
                    action: "decline".into(),
                    content: None,
                }
            };
            let _ = send_stdio_line(&stdin, json!({"jsonrpc":"2.0","id":id,"result":result})).await;
            continue;
        }
        if let Some(method) = message.get("method").and_then(Value::as_str) {
            metrics.lock().await.received_notifications += 1;
            if let Some(handler) = &notification_handler {
                handler(McpNotification {
                    method: method.to_owned(),
                    params: message.get("params").cloned(),
                });
            }
            continue;
        }
        let Some(id) = message.get("id").and_then(Value::as_u64) else {
            continue;
        };
        let Some(pending_request) = pending.lock().await.remove(&id) else {
            continue;
        };
        let result = if let Some(error) = message.get("error") {
            Err(parse_jsonrpc_error(error))
        } else {
            Ok(message.get("result").cloned().unwrap_or(Value::Null))
        };
        let _ = pending_request.sender.send(result);
    }
}

async fn send_stdio_line(stdin: &Arc<Mutex<ChildStdin>>, value: Value) -> Result<(), McpError> {
    let mut stdin = stdin.lock().await;
    let mut line =
        serde_json::to_vec(&value).map_err(|error| McpError::Protocol(error.to_string()))?;
    line.push(b'\n');
    stdin
        .write_all(&line)
        .await
        .map_err(|error| McpError::Request(error.to_string()))?;
    stdin
        .flush()
        .await
        .map_err(|error| McpError::Request(error.to_string()))
}

async fn fail_pending_stdio_requests(
    pending: &Arc<Mutex<HashMap<u64, PendingStdioRequest>>>,
    error: McpError,
) {
    let requests = pending
        .lock()
        .await
        .drain()
        .map(|(_, request)| request)
        .collect::<Vec<_>>();
    for request in requests {
        let _ = request.sender.send(Err(match &error {
            McpError::Request(message) => McpError::Request(message.clone()),
            McpError::Protocol(message) => McpError::Protocol(message.clone()),
            McpError::JsonRpc {
                code,
                message,
                data,
            } => McpError::JsonRpc {
                code: *code,
                message: message.clone(),
                data: data.clone(),
            },
            McpError::Unsupported(message) => McpError::Unsupported(message.clone()),
            McpError::CapabilityUnavailable(message) => {
                McpError::CapabilityUnavailable(message.clone())
            }
            McpError::Cancelled => McpError::Cancelled,
        }));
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

pub async fn list_all_resources(client: &dyn McpToolClient) -> Result<Vec<McpResource>, McpError> {
    let mut cursor = None;
    let mut resources = Vec::new();
    loop {
        let page = client.list_resources(cursor.as_deref()).await?;
        resources.extend(page.resources);
        cursor = page.next_cursor;
        if cursor.is_none() {
            return Ok(resources);
        }
    }
}

pub async fn list_all_resource_templates(
    client: &dyn McpToolClient,
) -> Result<Vec<McpResourceTemplate>, McpError> {
    let mut cursor = None;
    let mut templates = Vec::new();
    loop {
        let page = client.list_resource_templates(cursor.as_deref()).await?;
        templates.extend(page.resource_templates);
        cursor = page.next_cursor;
        if cursor.is_none() {
            return Ok(templates);
        }
    }
}

pub async fn list_all_prompts(client: &dyn McpToolClient) -> Result<Vec<McpPrompt>, McpError> {
    let mut cursor = None;
    let mut prompts = Vec::new();
    loop {
        let page = client.list_prompts(cursor.as_deref()).await?;
        prompts.extend(page.prompts);
        cursor = page.next_cursor;
        if cursor.is_none() {
            return Ok(prompts);
        }
    }
}

pub async fn list_all_tasks(client: &dyn McpToolClient) -> Result<Vec<McpTask>, McpError> {
    let mut cursor = None;
    let mut tasks = Vec::new();
    loop {
        let page = client.list_tasks(cursor.as_deref()).await?;
        tasks.extend(page.tasks);
        cursor = page.next_cursor;
        if cursor.is_none() {
            return Ok(tasks);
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
fn parse_mcp_body_with_progress(
    body: &str,
    on_progress: Option<&Arc<dyn Fn(McpProgressNotification) + Send + Sync>>,
) -> Result<Value, McpError> {
    let mut last = None;
    for line in body.lines() {
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(data.trim()) else {
            continue;
        };
        if value.get("method") == Some(&Value::String("notifications/progress".into())) {
            if let Some(params) = value.get("params") {
                if let Ok(progress) =
                    serde_json::from_value::<McpProgressNotification>(params.clone())
                {
                    if let Some(callback) = on_progress {
                        callback(progress);
                    }
                }
            }
        } else {
            last = Some(value);
        }
    }

    if let Some(value) = last {
        return Ok(value);
    }

    parse_mcp_body(body)
}

fn parse_mcp_line(line: &str) -> Option<Value> {
    let payload = line
        .strip_prefix("data:")
        .map(str::trim)
        .unwrap_or(line.trim());
    serde_json::from_str(payload).ok()
}

fn add_progress_token(mut params: Value, request_id: u64, enabled: bool) -> Value {
    if !enabled {
        return params;
    }
    if let Value::Object(object) = &mut params {
        let meta = object
            .entry("_meta")
            .or_insert_with(|| Value::Object(serde_json::Map::new()));
        if let Value::Object(meta) = meta {
            meta.entry("progressToken")
                .or_insert_with(|| Value::Number(request_id.into()));
        }
    }
    params
}

fn parse_jsonrpc_error(error: &Value) -> McpError {
    McpError::JsonRpc {
        code: error.get("code").and_then(Value::as_i64).unwrap_or(-32000),
        message: error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("MCP JSON-RPC request failed")
            .to_owned(),
        data: error.get("data").cloned(),
    }
}

fn dispatch_progress(
    value: &Value,
    on_progress: Option<&Arc<dyn Fn(McpProgressNotification) + Send + Sync>>,
) {
    let Some(callback) = on_progress else {
        return;
    };
    let Some(params) = value.get("params") else {
        return;
    };
    if let Ok(progress) = serde_json::from_value::<McpProgressNotification>(params.clone()) {
        callback(progress);
    }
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

    #[test]
    fn dispatches_progress_notifications_from_sse_payloads() {
        let updates = Arc::new(std::sync::Mutex::new(Vec::new()));
        let observed = Arc::clone(&updates);
        let callback: Arc<dyn Fn(McpProgressNotification) + Send + Sync> =
            Arc::new(move |update| {
                observed.lock().expect("updates").push(update.progress);
            });
        let body = concat!(
            "data: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\",\"params\":{\"progress\":0.25}}\n",
            "data: {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"ok\":true}}\n"
        );
        let value = parse_mcp_body_with_progress(body, Some(&callback)).expect("payload");
        assert_eq!(value["result"]["ok"], json!(true));
        assert_eq!(updates.lock().expect("updates").clone(), vec![0.25]);
    }

    #[test]
    fn negotiates_capabilities_without_treating_missing_capabilities_as_failure() {
        let capabilities: McpServerCapabilities = serde_json::from_value(json!({
            "tools": {"listChanged": true},
            "resources": {},
            "prompts": {"listChanged": true}
        }))
        .expect("capabilities");
        assert!(capabilities.supports("tools"));
        assert!(capabilities.supports("resources"));
        assert!(capabilities.supports("prompts"));
        assert!(!capabilities.supports("sampling"));
    }

    #[test]
    fn serializes_completion_references_and_task_statuses() {
        let reference = McpCompletionReference::Prompt {
            name: "greet".into(),
        };
        assert_eq!(
            serde_json::to_value(reference).expect("reference"),
            json!({
                "type": "ref/prompt",
                "name": "greet"
            })
        );
        let task: McpTask = serde_json::from_value(json!({
            "taskId": "task-1",
            "status": "working"
        }))
        .expect("task");
        assert_eq!(task.status, McpTaskStatus::Working);
    }
}
