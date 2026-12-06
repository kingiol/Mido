use mido_mcp::{list_all_tools, McpError, McpToolClient};
use mido_protocol::{create_id, AgentMessage, CoreEvent, JsonObject, JsonValue, ToolCallEnvelope};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClientStatus {
    Idle,
    Running,
    AwaitingClientTool,
    Finished,
    Cancelled,
    Error,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ToolCallSnapshot {
    #[serde(flatten)]
    pub envelope: ToolCallEnvelope,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_error: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ClientSnapshot {
    pub thread_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    pub status: ClientStatus,
    pub events: Vec<CoreEvent>,
    pub conversation_messages: Vec<AgentMessage>,
    pub shared_state: JsonObject,
    pub text_transcript: String,
    pub tool_calls: Vec<ToolCallSnapshot>,
    pub pending_interactive_tools: Vec<ToolCallSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonObject>,
}

#[derive(Clone, Debug)]
pub struct ClientRuntime {
    snapshot: ClientSnapshot,
    active_text_id: Option<String>,
    active_text: String,
}

pub async fn client_mcp_tool_definitions(
    client: &dyn McpToolClient,
    name_prefix: &str,
) -> Result<Vec<mido_protocol::ToolDefinition>, McpError> {
    let tools = list_all_tools(client).await?;
    Ok(tools
        .into_iter()
        .map(|tool| {
            mido_mcp::map_mcp_tool(
                &tool,
                mido_protocol::ToolExecutionPolicy::ClientAuto,
                name_prefix,
            )
        })
        .collect())
}

impl Default for ClientRuntime {
    fn default() -> Self {
        Self::new(None)
    }
}

impl ClientRuntime {
    pub fn new(thread_id: Option<String>) -> Self {
        Self {
            snapshot: ClientSnapshot {
                thread_id: thread_id.unwrap_or_else(|| create_id("thread")),
                run_id: None,
                status: ClientStatus::Idle,
                events: Vec::new(),
                conversation_messages: Vec::new(),
                shared_state: JsonObject::new(),
                text_transcript: String::new(),
                tool_calls: Vec::new(),
                pending_interactive_tools: Vec::new(),
                error: None,
            },
            active_text_id: None,
            active_text: String::new(),
        }
    }

    pub fn snapshot(&self) -> &ClientSnapshot {
        &self.snapshot
    }

    pub fn apply_event(&mut self, event: CoreEvent) {
        self.snapshot.run_id = Some(event_run_id(&event));
        match &event {
            CoreEvent::RunStarted { thread_id, .. } => {
                self.snapshot.status = ClientStatus::Running;
                if let Some(thread_id) = thread_id {
                    self.snapshot.thread_id = thread_id.clone();
                }
            }
            CoreEvent::TextStart { text_id, .. } => {
                self.active_text_id = Some(text_id.clone());
                self.active_text.clear();
            }
            CoreEvent::TextDelta { text_id, delta, .. } => {
                self.active_text_id = Some(text_id.clone());
                self.active_text.push_str(delta);
                self.snapshot.text_transcript.push_str(delta);
            }
            CoreEvent::TextEnd { text_id, text, .. } => {
                if self.active_text_id.as_deref() == Some(text_id) && self.active_text.is_empty() {
                    self.snapshot.text_transcript.push_str(text);
                }
                self.active_text_id = None;
                self.active_text.clear();
            }
            CoreEvent::ToolCallStart {
                base,
                tool_call_id,
                tool_id,
                tool_name,
                model_name,
                tool_runtime,
                execution_policy,
                timeout_ms,
            } => {
                let envelope = ToolCallEnvelope {
                    run_id: base.run_id.clone(),
                    message_id: base.message_id.clone(),
                    tool_call_id: tool_call_id.clone(),
                    tool_id: tool_id.clone(),
                    tool_name: tool_name.clone(),
                    model_name: model_name.clone(),
                    tool_runtime: tool_runtime.clone(),
                    execution_policy: execution_policy.clone(),
                    timeout_ms: *timeout_ms,
                    args: JsonObject::new(),
                    created_at: base.timestamp.clone(),
                };
                let snapshot = ToolCallSnapshot {
                    envelope,
                    status: "pending".into(),
                    output: None,
                    is_error: None,
                };
                self.snapshot.tool_calls.push(snapshot.clone());
                if matches!(
                    execution_policy,
                    mido_protocol::ToolExecutionPolicy::ClientInteractive
                ) {
                    self.snapshot.pending_interactive_tools.push(snapshot);
                }
            }
            CoreEvent::ToolCallEnd {
                tool_call_id, args, ..
            } => {
                if let Some(tool) = self
                    .snapshot
                    .tool_calls
                    .iter_mut()
                    .find(|tool| tool.envelope.tool_call_id == *tool_call_id)
                {
                    tool.envelope.args = args.clone();
                }
            }
            CoreEvent::ToolResult {
                tool_call_id,
                output,
                is_error,
                ..
            } => {
                if let Some(tool) = self
                    .snapshot
                    .tool_calls
                    .iter_mut()
                    .find(|tool| tool.envelope.tool_call_id == *tool_call_id)
                {
                    tool.status = "resolved".into();
                    tool.output = Some(output.clone());
                    tool.is_error = *is_error;
                }
                self.snapshot
                    .pending_interactive_tools
                    .retain(|tool| tool.envelope.tool_call_id != *tool_call_id);
            }
            CoreEvent::StateDelta { delta, .. } => {
                for (key, value) in delta {
                    self.snapshot
                        .shared_state
                        .insert(key.clone(), value.clone());
                }
            }
            CoreEvent::RunFinished { finish_reason, .. } => {
                self.snapshot.status = match finish_reason {
                    mido_protocol::RunFinishReason::Completed => ClientStatus::Finished,
                    mido_protocol::RunFinishReason::AwaitingClientTool => {
                        ClientStatus::AwaitingClientTool
                    }
                    mido_protocol::RunFinishReason::Cancelled => ClientStatus::Cancelled,
                };
            }
            CoreEvent::RunError { error, .. } => {
                self.snapshot.status = ClientStatus::Error;
                self.snapshot.error = Some(
                    serde_json::to_value(error)
                        .ok()
                        .and_then(|value| value.as_object().cloned())
                        .unwrap_or_default(),
                );
            }
            _ => {}
        }
        self.snapshot.events.push(event);
    }
}

fn event_run_id(event: &CoreEvent) -> String {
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
        | CoreEvent::RunError { base, .. } => base.run_id.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mido_protocol::{CoreEventBase, RunFinishReason, ToolExecutionPolicy, ToolRuntime};

    fn base(sequence: i64) -> CoreEventBase {
        CoreEventBase {
            event_id: format!("event-{sequence}"),
            sequence,
            run_id: "run-1".into(),
            message_id: format!("message-{sequence}"),
            timestamp: "2026-12-05T00:00:00.000Z".into(),
            trace: None,
        }
    }

    #[test]
    fn applies_streamed_text_and_interactive_tool_state() {
        let mut runtime = ClientRuntime::new(Some("thread-1".into()));
        runtime.apply_event(CoreEvent::RunStarted {
            base: base(1),
            thread_id: Some("thread-1".into()),
        });
        runtime.apply_event(CoreEvent::TextDelta {
            base: base(2),
            text_id: "text-1".into(),
            delta: "Hello".into(),
        });
        runtime.apply_event(CoreEvent::ToolCallStart {
            base: base(3),
            tool_call_id: "call-1".into(),
            tool_id: "client_interactive:approve".into(),
            tool_name: "approve".into(),
            model_name: "client_interactive__approve".into(),
            tool_runtime: ToolRuntime::Client,
            execution_policy: ToolExecutionPolicy::ClientInteractive,
            timeout_ms: None,
        });
        runtime.apply_event(CoreEvent::RunFinished {
            base: base(4),
            finish_reason: RunFinishReason::AwaitingClientTool,
            pending_tool_call_id: Some("call-1".into()),
            pending_tool_call_ids: None,
        });
        assert_eq!(runtime.snapshot().text_transcript, "Hello");
        assert_eq!(runtime.snapshot().status, ClientStatus::AwaitingClientTool);
        assert_eq!(runtime.snapshot().pending_interactive_tools.len(), 1);
    }
}
