use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

pub type JsonPrimitive = Value;
pub type JsonValue = Value;
pub type JsonObject = Map<String, Value>;
pub type JsonSchema = Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemaValidationError {
    pub message: String,
}

pub fn safe_validate_schema(
    schema: &JsonSchema,
    value: &Value,
) -> Result<(), SchemaValidationError> {
    let validator = jsonschema::validator_for(schema).map_err(|error| SchemaValidationError {
        message: error.to_string(),
    })?;
    let errors = validator
        .iter_errors(value)
        .map(|error| error.to_string())
        .collect::<Vec<_>>();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(SchemaValidationError {
            message: errors.join("; "),
        })
    }
}

pub fn validate_schema(schema: &JsonSchema, value: &Value, label: &str) -> Result<(), String> {
    safe_validate_schema(schema, value)
        .map_err(|error| format!("{label} does not match schema: {}", error.message))
}

pub const MIDO_PROTOCOL_VERSION: &str = "mido.protocol.v1";
pub const MIDO_SDK_VERSION: &str = "0.1.0";

pub fn core_protocol_schemas() -> BTreeMap<&'static str, JsonSchema> {
    [
        (
            "agentMessage",
            include_str!("../schemas/agentMessage.schema.json"),
        ),
        (
            "coreEvent",
            include_str!("../schemas/coreEvent.schema.json"),
        ),
        (
            "runCancelRequest",
            include_str!("../schemas/runCancelRequest.schema.json"),
        ),
        (
            "runCheckpoint",
            include_str!("../schemas/runCheckpoint.schema.json"),
        ),
        (
            "runResumeRequest",
            include_str!("../schemas/runResumeRequest.schema.json"),
        ),
        (
            "runStartRequest",
            include_str!("../schemas/runStartRequest.schema.json"),
        ),
        (
            "toolCallEnvelope",
            include_str!("../schemas/toolCallEnvelope.schema.json"),
        ),
        (
            "toolDefinition",
            include_str!("../schemas/toolDefinition.schema.json"),
        ),
        (
            "toolResultEnvelope",
            include_str!("../schemas/toolResultEnvelope.schema.json"),
        ),
        (
            "traceMetadata",
            include_str!("../schemas/traceMetadata.schema.json"),
        ),
    ]
    .into_iter()
    .map(|(name, schema)| {
        (
            name,
            serde_json::from_str(schema).expect("checked-in schema must be valid JSON"),
        )
    })
    .collect()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ToolExecutionPolicy {
    Server,
    ClientAuto,
    ClientInteractive,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ToolRuntime {
    Server,
    Client,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RunFinishReason {
    Completed,
    AwaitingClientTool,
    Cancelled,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TraceKind {
    Run,
    Model,
    Tool,
    State,
    Transport,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModelCallStatus {
    Running,
    Completed,
    Error,
    Cancelled,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TraceMetadata {
    pub trace_id: String,
    pub span_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_span_id: Option<String>,
    pub name: String,
    pub kind: TraceKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attributes: Option<JsonObject>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum MessagePart {
    #[serde(rename = "text")]
    Text { text: String },
    #[serde(rename = "reasoning")]
    Reasoning { text: String },
    #[serde(rename = "tool-call")]
    ToolCall {
        #[serde(rename = "toolCallId")]
        tool_call_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[serde(rename = "toolId")]
        tool_id: Option<String>,
        #[serde(rename = "toolName")]
        tool_name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[serde(rename = "modelName")]
        model_name: Option<String>,
        args: JsonObject,
        #[serde(rename = "executionPolicy")]
        execution_policy: ToolExecutionPolicy,
    },
    #[serde(rename = "tool-result")]
    ToolResult {
        #[serde(rename = "toolCallId")]
        tool_call_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[serde(rename = "toolId")]
        tool_id: Option<String>,
        #[serde(rename = "toolName")]
        tool_name: String,
        output: JsonValue,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[serde(rename = "isError")]
        is_error: Option<bool>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentMessage {
    pub id: String,
    pub role: String,
    pub content: Vec<MessagePart>,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ToolDefinitionBase {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "toolId")]
    pub tool_id: Option<String>,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "modelName")]
    pub model_name: Option<String>,
    pub description: String,
    pub input_schema: JsonSchema,
    pub result_schema: JsonSchema,
    #[serde(rename = "executionPolicy")]
    pub execution_policy: ToolExecutionPolicy,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<JsonObject>,
}

pub type ToolDefinition = ToolDefinitionBase;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunContextBudget {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_input_tokens: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reserve_output_tokens: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trigger_ratio: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_ratio: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ToolCallEnvelope {
    pub run_id: String,
    pub message_id: String,
    #[serde(rename = "toolCallId")]
    pub tool_call_id: String,
    #[serde(rename = "toolId")]
    pub tool_id: String,
    #[serde(rename = "toolName")]
    pub tool_name: String,
    #[serde(rename = "modelName")]
    pub model_name: String,
    #[serde(rename = "toolRuntime")]
    pub tool_runtime: ToolRuntime,
    #[serde(rename = "executionPolicy")]
    pub execution_policy: ToolExecutionPolicy,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: Option<f64>,
    pub args: JsonObject,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ToolResultEnvelope {
    pub run_id: String,
    pub message_id: String,
    #[serde(rename = "toolCallId")]
    pub tool_call_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "toolId")]
    pub tool_id: Option<String>,
    #[serde(rename = "toolName")]
    pub tool_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "modelName")]
    pub model_name: Option<String>,
    pub output: JsonValue,
    pub submitted_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "isError")]
    pub is_error: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunStartRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    pub messages: Vec<AgentMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_tools: Option<Vec<ToolDefinition>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_budget: Option<RunContextBudget>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<JsonObject>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<JsonObject>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunResumeRequest {
    pub run_id: String,
    pub tool_result: ToolResultEnvelope,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state_delta: Option<JsonObject>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunCancelRequest {
    pub run_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunCheckpoint {
    pub run_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    pub sequence: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_started_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_message_ids: Option<Vec<String>>,
    pub messages: Vec<AgentMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_tools: Option<Vec<ToolDefinition>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_budget: Option<RunContextBudget>,
    pub state: JsonObject,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<JsonObject>,
    pub pending_tool_calls: Vec<ToolCallEnvelope>,
    pub submitted_tool_results: Vec<ToolResultEnvelope>,
    pub processed_tool_call_ids: Vec<String>,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CoreEventBase {
    pub event_id: String,
    pub sequence: i64,
    pub run_id: String,
    pub message_id: String,
    pub timestamp: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trace: Option<TraceMetadata>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum CoreEvent {
    #[serde(rename = "RUN_STARTED")]
    RunStarted {
        #[serde(flatten)]
        base: CoreEventBase,
        #[serde(skip_serializing_if = "Option::is_none")]
        thread_id: Option<String>,
    },
    #[serde(rename = "TEXT_START")]
    TextStart {
        #[serde(flatten)]
        base: CoreEventBase,
        #[serde(rename = "textId")]
        text_id: String,
        role: String,
    },
    #[serde(rename = "TEXT_DELTA")]
    TextDelta {
        #[serde(flatten)]
        base: CoreEventBase,
        #[serde(rename = "textId")]
        text_id: String,
        delta: String,
    },
    #[serde(rename = "TEXT_END")]
    TextEnd {
        #[serde(flatten)]
        base: CoreEventBase,
        #[serde(rename = "textId")]
        text_id: String,
        text: String,
    },
    #[serde(rename = "REASONING_DELTA")]
    ReasoningDelta {
        #[serde(flatten)]
        base: CoreEventBase,
        #[serde(rename = "reasoningId")]
        reasoning_id: String,
        delta: String,
    },
    #[serde(rename = "TOOL_CALL_START")]
    ToolCallStart {
        #[serde(flatten)]
        base: CoreEventBase,
        #[serde(rename = "toolCallId")]
        tool_call_id: String,
        #[serde(rename = "toolId")]
        tool_id: String,
        #[serde(rename = "toolName")]
        tool_name: String,
        #[serde(rename = "modelName")]
        model_name: String,
        #[serde(rename = "toolRuntime")]
        tool_runtime: ToolRuntime,
        #[serde(rename = "executionPolicy")]
        execution_policy: ToolExecutionPolicy,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[serde(rename = "timeoutMs")]
        timeout_ms: Option<f64>,
    },
    #[serde(rename = "TOOL_CALL_ARGS")]
    ToolCallArgs {
        #[serde(flatten)]
        base: CoreEventBase,
        #[serde(rename = "toolCallId")]
        tool_call_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[serde(rename = "toolId")]
        tool_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        delta: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        args: Option<JsonObject>,
    },
    #[serde(rename = "TOOL_CALL_END")]
    ToolCallEnd {
        #[serde(flatten)]
        base: CoreEventBase,
        #[serde(rename = "toolCallId")]
        tool_call_id: String,
        #[serde(rename = "toolId")]
        tool_id: String,
        #[serde(rename = "toolName")]
        tool_name: String,
        #[serde(rename = "modelName")]
        model_name: String,
        #[serde(rename = "toolRuntime")]
        tool_runtime: ToolRuntime,
        #[serde(rename = "executionPolicy")]
        execution_policy: ToolExecutionPolicy,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[serde(rename = "timeoutMs")]
        timeout_ms: Option<f64>,
        args: JsonObject,
    },
    #[serde(rename = "TOOL_RESULT")]
    ToolResult {
        #[serde(flatten)]
        base: CoreEventBase,
        #[serde(rename = "toolCallId")]
        tool_call_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[serde(rename = "toolId")]
        tool_id: Option<String>,
        #[serde(rename = "toolName")]
        tool_name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[serde(rename = "modelName")]
        model_name: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[serde(rename = "toolRuntime")]
        tool_runtime: Option<ToolRuntime>,
        output: JsonValue,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[serde(rename = "isError")]
        is_error: Option<bool>,
    },
    #[serde(rename = "MODEL_CALL_START")]
    ModelCallStart {
        #[serde(flatten)]
        base: CoreEventBase,
        #[serde(rename = "modelCallId")]
        model_call_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        provider: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        model: Option<String>,
    },
    #[serde(rename = "MODEL_CALL_END")]
    ModelCallEnd {
        #[serde(flatten)]
        base: CoreEventBase,
        #[serde(rename = "modelCallId")]
        model_call_id: String,
        status: ModelCallStatus,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[serde(rename = "finishReason")]
        finish_reason: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        provider: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[serde(rename = "providerRequestId")]
        provider_request_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        usage: Option<ModelUsage>,
    },
    #[serde(rename = "STATE_DELTA")]
    StateDelta {
        #[serde(flatten)]
        base: CoreEventBase,
        delta: JsonObject,
    },
    #[serde(rename = "RUN_FINISHED")]
    RunFinished {
        #[serde(flatten)]
        base: CoreEventBase,
        #[serde(rename = "finishReason")]
        finish_reason: RunFinishReason,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[serde(rename = "pendingToolCallId")]
        pending_tool_call_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[serde(rename = "pendingToolCallIds")]
        pending_tool_call_ids: Option<Vec<String>>,
    },
    #[serde(rename = "RUN_ERROR")]
    RunError {
        #[serde(flatten)]
        base: CoreEventBase,
        error: RunError,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunError {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retryable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<JsonObject>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelUsage {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_tokens: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelProviderMetadata {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<ModelUsage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_finish_reason: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelCallTraceSummary {
    #[serde(rename = "modelCallId")]
    pub model_call_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub status: ModelCallStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "finishReason")]
    pub finish_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "providerRequestId")]
    pub provider_request_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<ModelUsage>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ToolCallTraceSummary {
    #[serde(rename = "toolCallId")]
    pub tool_call_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "toolId")]
    pub tool_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "toolName")]
    pub tool_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "modelName")]
    pub model_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "toolRuntime")]
    pub tool_runtime: Option<ToolRuntime>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "executionPolicy")]
    pub execution_policy: Option<ToolExecutionPolicy>,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "isError")]
    pub is_error: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonValue>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunTraceError {
    pub event_id: String,
    pub sequence: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "toolCallId")]
    pub tool_call_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunTraceSummary {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<f64>,
    pub event_count: usize,
    pub model_calls: Vec<ModelCallTraceSummary>,
    pub tool_calls: Vec<ToolCallTraceSummary>,
    pub errors: Vec<RunTraceError>,
}

pub fn build_run_trace(events: &[CoreEvent]) -> RunTraceSummary {
    let mut ordered = events.to_vec();
    ordered.sort_by_key(event_sequence);
    let run_id = ordered
        .first()
        .map(|event| event_base(event).run_id.clone());
    let thread_id = ordered.iter().find_map(|event| match event {
        CoreEvent::RunStarted { thread_id, .. } => thread_id.clone(),
        _ => None,
    });
    let mut status = "unknown".to_string();
    let mut model_calls = Vec::new();
    let mut tools = BTreeMap::<String, ToolCallTraceSummary>::new();
    let mut errors = Vec::new();
    for event in &ordered {
        match event {
            CoreEvent::RunStarted { .. } => status = "running".into(),
            CoreEvent::ModelCallStart {
                model_call_id,
                provider,
                model,
                ..
            } => model_calls.push(ModelCallTraceSummary {
                model_call_id: model_call_id.clone(),
                provider: provider.clone(),
                model: model.clone(),
                status: ModelCallStatus::Running,
                started_at: Some(event_base(event).timestamp.clone()),
                ended_at: None,
                duration_ms: None,
                finish_reason: None,
                provider_request_id: None,
                usage: None,
            }),
            CoreEvent::ModelCallEnd {
                model_call_id,
                status: call_status,
                finish_reason,
                provider,
                model,
                provider_request_id,
                usage,
                ..
            } => {
                if let Some(call) = model_calls
                    .iter_mut()
                    .find(|call| call.model_call_id == *model_call_id)
                {
                    call.status = call_status.clone();
                    call.ended_at = Some(event_base(event).timestamp.clone());
                    call.finish_reason = finish_reason.clone();
                    call.provider = provider.clone().or_else(|| call.provider.clone());
                    call.model = model.clone().or_else(|| call.model.clone());
                    call.provider_request_id = provider_request_id.clone();
                    call.usage = usage.clone();
                }
            }
            CoreEvent::ToolCallStart {
                tool_call_id,
                tool_id,
                tool_name,
                model_name,
                tool_runtime,
                execution_policy,
                ..
            } => {
                tools.insert(
                    tool_call_id.clone(),
                    ToolCallTraceSummary {
                        tool_call_id: tool_call_id.clone(),
                        tool_id: Some(tool_id.clone()),
                        tool_name: Some(tool_name.clone()),
                        model_name: Some(model_name.clone()),
                        tool_runtime: Some(tool_runtime.clone()),
                        execution_policy: Some(execution_policy.clone()),
                        status: "pending".into(),
                        started_at: Some(event_base(event).timestamp.clone()),
                        ended_at: None,
                        duration_ms: None,
                        is_error: None,
                        error: None,
                    },
                );
            }
            CoreEvent::ToolResult {
                tool_call_id,
                output,
                is_error,
                ..
            } => {
                if let Some(tool) = tools.get_mut(tool_call_id) {
                    tool.status = if is_error.unwrap_or(false) {
                        "error"
                    } else {
                        "completed"
                    }
                    .into();
                    tool.ended_at = Some(event_base(event).timestamp.clone());
                    tool.is_error = *is_error;
                    if is_error.unwrap_or(false) {
                        tool.error = Some(output.clone());
                    }
                }
            }
            CoreEvent::RunFinished { finish_reason, .. } => {
                status = match finish_reason {
                    RunFinishReason::Completed => "completed",
                    RunFinishReason::AwaitingClientTool => "awaiting_client_tool",
                    RunFinishReason::Cancelled => "cancelled",
                }
                .into()
            }
            CoreEvent::RunError { error, .. } => {
                status = "error".into();
                errors.push(RunTraceError {
                    event_id: event_base(event).event_id.clone(),
                    sequence: event_base(event).sequence,
                    code: Some(error.code.clone()),
                    message: Some(error.message.clone()),
                    tool_call_id: None,
                });
            }
            _ => {}
        }
    }
    RunTraceSummary {
        run_id,
        thread_id,
        status,
        started_at: ordered
            .first()
            .map(|event| event_base(event).timestamp.clone()),
        ended_at: ordered
            .last()
            .map(|event| event_base(event).timestamp.clone()),
        duration_ms: None,
        event_count: ordered.len(),
        model_calls,
        tool_calls: tools.into_values().collect(),
        errors,
    }
}

fn event_sequence(event: &CoreEvent) -> i64 {
    event_base(event).sequence
}

fn event_base(event: &CoreEvent) -> &CoreEventBase {
    match event {
        CoreEvent::RunStarted { base, .. }
        | CoreEvent::TextStart { base, .. }
        | CoreEvent::TextDelta { base, .. }
        | CoreEvent::TextEnd { base, .. }
        | CoreEvent::ReasoningDelta { base, .. }
        | CoreEvent::ToolCallStart { base, .. }
        | CoreEvent::ToolCallArgs { base, .. }
        | CoreEvent::ToolCallEnd { base, .. }
        | CoreEvent::ToolResult { base, .. }
        | CoreEvent::ModelCallStart { base, .. }
        | CoreEvent::ModelCallEnd { base, .. }
        | CoreEvent::StateDelta { base, .. }
        | CoreEvent::RunFinished { base, .. }
        | CoreEvent::RunError { base, .. } => base,
    }
}

pub fn create_id(prefix: &str) -> String {
    format!("{}_{}", prefix, uuid::Uuid::new_v4())
}

pub fn now_iso() -> String {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let seconds = duration.as_secs();
    let millis = duration.subsec_millis();
    format_epoch_iso(seconds, millis)
}

fn format_epoch_iso(seconds: u64, millis: u32) -> String {
    let days = seconds / 86_400;
    let day_seconds = seconds % 86_400;
    let (year, month, day) = civil_from_days(days as i64);
    let hour = day_seconds / 3_600;
    let minute = (day_seconds % 3_600) / 60;
    let second = day_seconds % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    (y, m, d)
}

pub fn stable_stringify(value: &Value) -> String {
    let normalized = sort_json(value);
    serde_json::to_string(&normalized).unwrap_or_else(|_| "null".to_string())
}

fn sort_json(value: &Value) -> Value {
    match value {
        Value::Object(object) => {
            let sorted = object
                .iter()
                .map(|(key, value)| (key.clone(), sort_json(value)))
                .collect::<BTreeMap<_, _>>();
            Value::Object(sorted.into_iter().collect())
        }
        Value::Array(items) => Value::Array(items.iter().map(sort_json).collect()),
        other => other.clone(),
    }
}

pub fn infer_tool_runtime(policy: &ToolExecutionPolicy) -> ToolRuntime {
    match policy {
        ToolExecutionPolicy::Server => ToolRuntime::Server,
        ToolExecutionPolicy::ClientAuto | ToolExecutionPolicy::ClientInteractive => {
            ToolRuntime::Client
        }
    }
}

pub fn create_tool_id(policy: &ToolExecutionPolicy, name: &str) -> String {
    format!("{}:{}", policy_name(policy), name)
}

pub fn create_tool_model_name(policy: &ToolExecutionPolicy, name: &str) -> String {
    format!("{}__{}", policy_name(policy), name)
}

fn policy_name(policy: &ToolExecutionPolicy) -> &'static str {
    match policy {
        ToolExecutionPolicy::Server => "server",
        ToolExecutionPolicy::ClientAuto => "client_auto",
        ToolExecutionPolicy::ClientInteractive => "client_interactive",
    }
}

pub fn normalize_tool_definition(mut definition: ToolDefinition) -> ToolDefinition {
    if definition.tool_id.is_none() {
        definition.tool_id = Some(create_tool_id(
            &definition.execution_policy,
            &definition.name,
        ));
    }
    if definition.model_name.is_none() {
        definition.model_name = Some(create_tool_model_name(
            &definition.execution_policy,
            &definition.name,
        ));
    }
    definition
}

pub fn is_client_tool(definition: &ToolDefinition) -> bool {
    matches!(
        definition.execution_policy,
        ToolExecutionPolicy::ClientAuto | ToolExecutionPolicy::ClientInteractive
    )
}

pub fn is_server_tool(definition: &ToolDefinition) -> bool {
    matches!(definition.execution_policy, ToolExecutionPolicy::Server)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn serializes_core_event_with_protocol_field_names() {
        let event = CoreEvent::TextDelta {
            base: CoreEventBase {
                event_id: "event_1".into(),
                sequence: 1,
                run_id: "run_1".into(),
                message_id: "message_1".into(),
                timestamp: "2026-12-05T00:00:00.000Z".into(),
                trace: None,
            },
            text_id: "text_1".into(),
            delta: "hello".into(),
        };
        let value = serde_json::to_value(&event).expect("event should serialize");
        assert_eq!(value["type"], "TEXT_DELTA");
        assert_eq!(value["eventId"], "event_1");
        assert_eq!(value["textId"], "text_1");
        assert_eq!(value["delta"], "hello");
        assert_eq!(
            serde_json::from_value::<CoreEvent>(value).expect("event should round trip"),
            event
        );
    }

    #[test]
    fn normalizes_tool_ids_like_typescript_protocol_core() {
        let tool = normalize_tool_definition(ToolDefinition {
            tool_id: None,
            name: "lookup".into(),
            model_name: None,
            description: "Lookup".into(),
            input_schema: json!({"type": "object"}),
            result_schema: json!({"type": "object"}),
            execution_policy: ToolExecutionPolicy::ClientAuto,
            timeout_ms: None,
            metadata: None,
        });
        assert_eq!(tool.tool_id.as_deref(), Some("client_auto:lookup"));
        assert_eq!(tool.model_name.as_deref(), Some("client_auto__lookup"));
    }

    #[test]
    fn stable_stringify_sorts_nested_objects() {
        let value = json!({"z": 1, "a": {"d": true, "b": false}});
        assert_eq!(
            stable_stringify(&value),
            r#"{"a":{"b":false,"d":true},"z":1}"#
        );
    }

    #[test]
    fn validates_against_checked_in_conformance_schema() {
        let schemas = core_protocol_schemas();
        let request = json!({"messages": []});
        validate_schema(
            schemas.get("runStartRequest").expect("schema"),
            &request,
            "runStartRequest",
        )
        .expect("minimal run request should validate");
        assert!(validate_schema(
            schemas.get("runStartRequest").expect("schema"),
            &json!({}),
            "runStartRequest"
        )
        .is_err());
    }
}
