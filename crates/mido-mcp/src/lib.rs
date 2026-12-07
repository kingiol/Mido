use async_trait::async_trait;
use mido_protocol::{JsonObject, JsonSchema, JsonValue, ToolDefinition, ToolExecutionPolicy};
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;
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

pub type McpElicitationHandler = Arc<
    dyn Fn(
            McpElicitationRequest,
        ) -> Pin<Box<dyn Future<Output = Result<McpElicitationResult, McpError>> + Send>>
        + Send
        + Sync,
>;

#[derive(Clone, Default)]
pub struct McpRequestOptions {
    pub cancellation: Option<CancellationToken>,
    pub timeout: Option<Duration>,
    pub on_progress: Option<Arc<dyn Fn(McpProgressNotification) + Send + Sync>>,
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
    #[error("MCP capability is unsupported: {0}")]
    Unsupported(String),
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
        let request = self
            .client
            .post(&self.url)
            .headers(headers)
            .json(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
            .send();
        let response = if let Some(cancellation) = options.cancellation.clone() {
            tokio::select! {
                _ = cancellation.cancelled() => return Err(McpError::Cancelled),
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
        let body = response
            .text()
            .await
            .map_err(|error| McpError::Request(error.to_string()))?;
        if let Some(session_id) = session_id {
            self.state.lock().await.session_id = Some(session_id);
        }
        let value = parse_mcp_body_with_progress(&body, options.on_progress.as_ref())?;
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

    async fn call_tool_with_options(
        &self,
        name: &str,
        arguments: Option<JsonObject>,
        options: McpRequestOptions,
    ) -> Result<JsonValue, McpError> {
        if !self.state.lock().await.initialized {
            self.connect().await?;
        }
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

    async fn list_prompts(&self, cursor: Option<&str>) -> Result<McpPromptPage, McpError> {
        if !self.state.lock().await.initialized {
            self.connect().await?;
        }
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
        let result = self
            .request(
                "prompts/get",
                json!({ "name": name, "arguments": arguments.unwrap_or_default() }),
            )
            .await?;
        serde_json::from_value(result).map_err(|error| McpError::Protocol(error.to_string()))
    }
}

pub struct StdioMcpClient {
    client_name: String,
    client_version: String,
    child: Arc<Mutex<Option<Child>>>,
    stdin: Arc<Mutex<ChildStdin>>,
    stdout: Arc<Mutex<BufReader<ChildStdout>>>,
    request_id: Arc<Mutex<u64>>,
    request_lock: Arc<Mutex<()>>,
    initialized: Arc<Mutex<bool>>,
    elicitation_handler: Option<McpElicitationHandler>,
}

impl StdioMcpClient {
    pub async fn new(
        command: impl Into<String>,
        args: Vec<String>,
        client_name: impl Into<String>,
        client_version: impl Into<String>,
    ) -> Result<Self, McpError> {
        Self::with_options(command, args, client_name, client_version, None, None, None).await
    }

    pub async fn with_options(
        command: impl Into<String>,
        args: Vec<String>,
        client_name: impl Into<String>,
        client_version: impl Into<String>,
        env: Option<BTreeMap<String, String>>,
        cwd: Option<String>,
        elicitation_handler: Option<McpElicitationHandler>,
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
        Ok(Self {
            client_name: client_name.into(),
            client_version: client_version.into(),
            child: Arc::new(Mutex::new(Some(child))),
            stdin: Arc::new(Mutex::new(stdin)),
            stdout: Arc::new(Mutex::new(BufReader::new(stdout))),
            request_id: Arc::new(Mutex::new(0)),
            request_lock: Arc::new(Mutex::new(())),
            initialized: Arc::new(Mutex::new(false)),
            elicitation_handler,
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

    async fn send_notification(&self, method: &str, params: Value) -> Result<(), McpError> {
        self.send_line(json!({"jsonrpc":"2.0","method":method,"params":params}))
            .await
    }

    async fn send_line(&self, value: Value) -> Result<(), McpError> {
        let mut stdin = self.stdin.lock().await;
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

    async fn request(
        &self,
        method: &str,
        params: Value,
        options: McpRequestOptions,
    ) -> Result<Value, McpError> {
        let _request_guard = self.request_lock.lock().await;
        let id = {
            let mut next = self.request_id.lock().await;
            *next += 1;
            *next
        };
        self.send_line(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
            .await?;
        let read = async {
            let mut line = String::new();
            loop {
                line.clear();
                let count = self
                    .stdout
                    .lock()
                    .await
                    .read_line(&mut line)
                    .await
                    .map_err(|error| McpError::Request(error.to_string()))?;
                if count == 0 {
                    return Err(McpError::Request("MCP stdio server exited".into()));
                }
                let message: Value = serde_json::from_str(line.trim())
                    .map_err(|error| McpError::Protocol(error.to_string()))?;
                if message.get("method") == Some(&Value::String("notifications/progress".into())) {
                    if let Some(callback) = options.on_progress.as_ref() {
                        if let Some(params) = message.get("params") {
                            if let Ok(progress) =
                                serde_json::from_value::<McpProgressNotification>(params.clone())
                            {
                                callback(progress);
                            }
                        }
                    }
                    continue;
                }
                if message.get("method") == Some(&Value::String("elicitation/create".into())) {
                    self.respond_to_elicitation(&message).await?;
                    continue;
                }
                if message.get("id") == Some(&json!(id)) {
                    if let Some(error) = message.get("error") {
                        return Err(McpError::Protocol(error.to_string()));
                    }
                    return Ok(message.get("result").cloned().unwrap_or(Value::Null));
                }
            }
        };
        let result = if let Some(cancellation) = options.cancellation {
            tokio::select! {
                _ = cancellation.cancelled() => {
                    let _ = self.send_notification("notifications/cancelled", json!({"requestId":id,"reason":"cancelled"})).await;
                    Err(McpError::Cancelled)
                }
                result = read => result,
            }
        } else if let Some(timeout) = options.timeout {
            tokio::time::timeout(timeout, read)
                .await
                .map_err(|_| McpError::Request("MCP request timed out".into()))?
        } else {
            read.await
        };
        result
    }

    async fn respond_to_elicitation(&self, message: &Value) -> Result<(), McpError> {
        let id = message.get("id").cloned().unwrap_or(Value::Null);
        let request = message.get("params").cloned().unwrap_or_else(|| json!({}));
        let request = serde_json::from_value::<McpElicitationRequest>(request)
            .map_err(|error| McpError::Protocol(error.to_string()))?;
        let result = if let Some(handler) = &self.elicitation_handler {
            handler(request).await?
        } else {
            McpElicitationResult {
                action: "decline".into(),
                content: None,
            }
        };
        self.send_line(json!({"jsonrpc":"2.0","id":id,"result":result}))
            .await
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
}
