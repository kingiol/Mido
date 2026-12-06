use async_trait::async_trait;
use futures_core::Stream;
use futures_util::StreamExt;
use mido_protocol::{
    create_id, infer_tool_runtime, normalize_tool_definition, now_iso, AgentMessage, CoreEvent,
    CoreEventBase, JsonObject, JsonValue, MessagePart, ModelCallStatus, ModelProviderMetadata,
    RunCancelRequest, RunCheckpoint, RunError, RunFinishReason, RunResumeRequest, RunStartRequest,
    ToolCallEnvelope, ToolDefinition, ToolExecutionPolicy, ToolResultEnvelope,
};
use mido_store::{
    EventStore, InMemorySessionStore as DurableInMemorySessionStore, SessionStore, StorageScope,
    ThreadSnapshot, ThreadStore,
};
use mido_toolkit::InMemoryMemoryStore;
use policy::{ToolPolicyAction, ToolPolicyContext, ToolPolicyDecision, ToolPolicyProvider};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use thiserror::Error;
use tokio::sync::mpsc;
use tokio::sync::{Mutex, RwLock};
use tokio_stream::wrappers::ReceiverStream;
use tokio_util::sync::CancellationToken;

pub mod adapters;
pub mod agents;
pub mod mcp;
pub mod memory;
pub mod policy;
pub mod toolkit;

#[derive(Clone, Debug)]
pub struct ModelAdapterInput {
    pub run_id: String,
    pub thread_id: Option<String>,
    pub messages: Vec<AgentMessage>,
    pub tools: Vec<ToolDefinition>,
    pub state: JsonObject,
    pub metadata: Option<JsonObject>,
}

#[derive(Clone, Debug)]
pub enum ModelEvent {
    ReasoningDelta {
        delta: String,
    },
    TextStart {
        text_id: Option<String>,
    },
    TextDelta {
        text_id: Option<String>,
        delta: String,
    },
    TextEnd {
        text_id: Option<String>,
        text: Option<String>,
    },
    ToolCall {
        tool_call_id: Option<String>,
        tool_id: Option<String>,
        tool_name: String,
        model_name: Option<String>,
        args: JsonObject,
    },
    StateDelta {
        delta: JsonObject,
    },
    Done {
        finish_reason: Option<String>,
        provider_metadata: Option<ModelProviderMetadata>,
    },
    Error {
        code: String,
        message: String,
        retryable: bool,
        details: Option<JsonObject>,
        provider_metadata: Option<ModelProviderMetadata>,
    },
}

pub type ModelEventStream =
    std::pin::Pin<Box<dyn Stream<Item = Result<ModelEvent, ModelAdapterError>> + Send>>;

#[derive(Debug, Error)]
pub enum ModelAdapterError {
    #[error("model adapter failed: {0}")]
    Failed(String),
}

#[async_trait]
pub trait ModelAdapter: Send + Sync {
    async fn run(&self, input: ModelAdapterInput) -> Result<ModelEventStream, ModelAdapterError>;
}

#[derive(Clone, Debug)]
pub struct ToolExecutionContext {
    pub run_id: String,
    pub thread_id: Option<String>,
    pub state: JsonObject,
    pub messages: Vec<AgentMessage>,
    pub tool_call: Option<ToolCallEnvelope>,
}

#[derive(Debug, Error)]
pub enum ToolExecutionError {
    #[error("tool execution failed: {0}")]
    Failed(String),
}

pub type ToolHandler = Arc<dyn Fn(JsonObject, ToolExecutionContext) -> ToolFuture + Send + Sync>;
pub type ToolFuture = std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<JsonValue, ToolExecutionError>> + Send>,
>;
pub type CoreEventStream = std::pin::Pin<Box<dyn futures_core::Stream<Item = CoreEvent> + Send>>;

struct EventCollector {
    events: Vec<CoreEvent>,
    sender: Option<mpsc::Sender<CoreEvent>>,
    sequence_offset: i64,
}

impl EventCollector {
    fn with_offset(sender: Option<mpsc::Sender<CoreEvent>>, sequence_offset: i64) -> Self {
        Self {
            events: Vec::new(),
            sender,
            sequence_offset,
        }
    }
    async fn push(&mut self, mut event: CoreEvent) {
        assign_event_sequence(
            &mut event,
            self.sequence_offset + self.events.len() as i64 + 1,
        );
        if let Some(sender) = &self.sender {
            let _ = sender.send(event.clone()).await;
        }
        self.events.push(event);
    }
    fn into_events(self) -> Vec<CoreEvent> {
        self.events
    }
}

#[derive(Clone)]
pub struct RegisteredTool {
    pub definition: ToolDefinition,
    pub handler: Option<ToolHandler>,
}

#[derive(Debug, Error)]
pub enum AgentRunnerError {
    #[error("run failed: {0}")]
    Run(String),
}

#[derive(Clone)]
pub struct AgentRunner {
    adapter: Arc<dyn ModelAdapter>,
    session_store: Arc<dyn SessionStore>,
    event_store: Option<Arc<dyn EventStore>>,
    thread_store: Option<Arc<dyn ThreadStore>>,
    memory_store: Option<Arc<Mutex<InMemoryMemoryStore>>>,
    auto_write_memory: bool,
    system_prompt: Option<String>,
    skill_instructions: Vec<String>,
    storage_scope: StorageScope,
    tools: Arc<RwLock<HashMap<String, RegisteredTool>>>,
    cancellations: Arc<Mutex<HashMap<String, CancellationToken>>>,
    tool_policy: Option<ToolPolicyProvider>,
}

impl AgentRunner {
    pub fn new(adapter: Arc<dyn ModelAdapter>) -> Self {
        Self {
            adapter,
            session_store: Arc::new(DurableInMemorySessionStore::default()),
            event_store: None,
            thread_store: None,
            memory_store: None,
            auto_write_memory: false,
            system_prompt: None,
            skill_instructions: Vec::new(),
            storage_scope: StorageScope {
                segments: vec!["default".into()],
            },
            tools: Arc::new(RwLock::new(HashMap::new())),
            cancellations: Arc::new(Mutex::new(HashMap::new())),
            tool_policy: None,
        }
    }

    pub fn with_session_store<S: SessionStore + 'static>(mut self, session_store: S) -> Self {
        self.session_store = Arc::new(session_store);
        self
    }

    pub fn with_storage_scope(mut self, storage_scope: StorageScope) -> Self {
        self.storage_scope = storage_scope;
        self
    }

    pub fn with_event_store<S: EventStore + 'static>(mut self, event_store: S) -> Self {
        self.event_store = Some(Arc::new(event_store));
        self
    }

    pub fn with_thread_store<S: ThreadStore + 'static>(mut self, thread_store: S) -> Self {
        self.thread_store = Some(Arc::new(thread_store));
        self
    }

    pub fn with_memory_store(mut self, memory_store: Arc<Mutex<InMemoryMemoryStore>>) -> Self {
        self.memory_store = Some(memory_store);
        self
    }

    pub fn with_auto_write_memory(mut self, enabled: bool) -> Self {
        self.auto_write_memory = enabled;
        self
    }

    pub fn with_system_prompt(mut self, system_prompt: impl Into<String>) -> Self {
        self.system_prompt = Some(system_prompt.into());
        self
    }

    pub fn with_skill_instructions(mut self, instructions: Vec<String>) -> Self {
        self.skill_instructions = instructions;
        self
    }

    pub fn with_skill_packages(self, packages: Vec<mido_skills::SkillPackage>) -> Self {
        self.with_skill_instructions(
            packages
                .into_iter()
                .map(|package| package.instructions)
                .collect(),
        )
    }

    pub fn with_tool_policy(mut self, tool_policy: ToolPolicyProvider) -> Self {
        self.tool_policy = Some(tool_policy);
        self
    }

    pub async fn register_tool(&self, tool: RegisteredTool) -> ToolDefinition {
        let definition = normalize_tool_definition(tool.definition);
        let tool_id = definition.tool_id.clone().expect("normalized tool id");
        self.tools.write().await.insert(
            tool_id,
            RegisteredTool {
                definition: definition.clone(),
                handler: tool.handler,
            },
        );
        definition
    }

    pub async fn unregister_tool(&self, tool_id: &str) -> bool {
        self.tools.write().await.remove(tool_id).is_some()
    }

    pub async fn list_tools(&self) -> Vec<ToolDefinition> {
        self.tools
            .read()
            .await
            .values()
            .map(|tool| tool.definition.clone())
            .collect()
    }

    pub async fn run(&self, request: RunStartRequest) -> Vec<CoreEvent> {
        self.run_with_sender(request, None).await
    }

    pub fn run_stream(&self, request: RunStartRequest) -> CoreEventStream {
        let (sender, receiver) = mpsc::channel(64);
        let runner = self.clone();
        tokio::spawn(async move {
            let _ = runner.run_with_sender(request, Some(sender)).await;
        });
        Box::pin(ReceiverStream::new(receiver))
    }

    async fn run_with_sender(
        &self,
        request: RunStartRequest,
        sender: Option<mpsc::Sender<CoreEvent>>,
    ) -> Vec<CoreEvent> {
        let run_id = request.run_id.clone().unwrap_or_else(|| create_id("run"));
        let thread_context = request.thread_id.clone().map(|thread_id| {
            (
                thread_id,
                request.messages.clone(),
                request.state.clone().unwrap_or_default(),
                request.metadata.clone(),
            )
        });
        let memory_input = request
            .messages
            .iter()
            .filter_map(|message| {
                message.content.iter().find_map(|part| match part {
                    MessagePart::Text { text } => Some(text.as_str()),
                    _ => None,
                })
            })
            .collect::<Vec<_>>()
            .join("\n");
        let token = CancellationToken::new();
        self.cancellations
            .lock()
            .await
            .insert(run_id.clone(), token.clone());
        let result = self.run_inner(run_id.clone(), request, token, sender).await;
        let result = self.persist_events(result).await;
        self.autowrite_memory(&memory_input, &result, &run_id).await;
        if let Some((thread_id, messages, state, metadata)) = thread_context {
            self.persist_thread(thread_id, messages, state, metadata)
                .await;
        }
        self.cancellations.lock().await.remove(&run_id);
        result
    }

    pub async fn resume(&self, request: RunResumeRequest) -> Vec<CoreEvent> {
        self.resume_with_sender(request, None).await
    }

    pub fn resume_stream(&self, request: RunResumeRequest) -> CoreEventStream {
        let (sender, receiver) = mpsc::channel(64);
        let runner = self.clone();
        tokio::spawn(async move {
            let _ = runner.resume_with_sender(request, Some(sender)).await;
        });
        Box::pin(ReceiverStream::new(receiver))
    }

    async fn resume_with_sender(
        &self,
        request: RunResumeRequest,
        sender: Option<mpsc::Sender<CoreEvent>>,
    ) -> Vec<CoreEvent> {
        let checkpoint = match self
            .session_store
            .load_checkpoint(&self.storage_scope, &request.run_id)
            .await
        {
            Ok(Some(checkpoint)) => checkpoint,
            Ok(None) => {
                return vec![self.error_event(
                    &request.run_id,
                    "checkpoint_not_found",
                    "Run checkpoint was not found",
                    false,
                )]
            }
            Err(error) => {
                return vec![self.error_event(
                    &request.run_id,
                    "checkpoint_load_failed",
                    &error.to_string(),
                    true,
                )]
            }
        };

        if checkpoint
            .processed_tool_call_ids
            .iter()
            .any(|id| id == &request.tool_result.tool_call_id)
        {
            if let Some(existing) = checkpoint
                .submitted_tool_results
                .iter()
                .find(|item| item.tool_call_id == request.tool_result.tool_call_id)
            {
                if existing == &request.tool_result {
                    return vec![self.finished_event(
                        &checkpoint,
                        RunFinishReason::AwaitingClientTool,
                        None,
                    )];
                }
            }
            return vec![self.error_event(
                &request.run_id,
                "tool_result_conflict",
                "Tool result conflicts with a previous submission",
                false,
            )];
        }

        let pending_call = checkpoint
            .pending_tool_calls
            .iter()
            .find(|call| call.tool_call_id == request.tool_result.tool_call_id)
            .cloned();
        let Some(pending_call) = pending_call else {
            return vec![self.error_event(
                &request.run_id,
                "unknown_tool_call",
                "Tool call is not pending",
                false,
            )];
        };
        if let Some(definition) = self
            .find_tool(
                &checkpoint,
                Some(&pending_call.tool_id),
                &pending_call.tool_name,
                Some(&pending_call.model_name),
            )
            .await
        {
            if self.policy_decision(
                ToolPolicyAction::Resume,
                &checkpoint,
                &definition,
                Some(&pending_call.args),
            ) != ToolPolicyDecision::Allow
            {
                return vec![self.error_event(
                    &request.run_id,
                    "tool_policy_denied",
                    "Tool result resume was denied by policy",
                    false,
                )];
            }
            if let Err(error) = mido_protocol::validate_schema(
                &definition.result_schema,
                &request.tool_result.output,
                "tool result",
            ) {
                return vec![self.error_event(
                    &request.run_id,
                    "tool_result_invalid",
                    &error,
                    false,
                )];
            }
        }

        let mut checkpoint = checkpoint;
        checkpoint
            .submitted_tool_results
            .push(request.tool_result.clone());
        checkpoint
            .processed_tool_call_ids
            .push(request.tool_result.tool_call_id.clone());
        checkpoint
            .pending_tool_calls
            .retain(|call| call.tool_call_id != request.tool_result.tool_call_id);
        if let Some(delta) = request.state_delta {
            for (key, value) in delta {
                checkpoint.state.insert(key, value);
            }
        }
        if let Err(error) = self
            .session_store
            .delete_checkpoint(&self.storage_scope, &request.run_id)
            .await
        {
            return vec![self.error_event(
                &request.run_id,
                "checkpoint_delete_failed",
                &error.to_string(),
                true,
            )];
        }

        let token = CancellationToken::new();
        self.cancellations
            .lock()
            .await
            .insert(request.run_id.clone(), token.clone());
        let mut events = Vec::new();
        let tool_result_event = self.tool_result_event(&checkpoint, &request.tool_result);
        if let Some(sender) = &sender {
            let _ = sender.send(tool_result_event.clone()).await;
        }
        events.push(tool_result_event);
        checkpoint.messages.push(tool_message(&request.tool_result));
        let thread_snapshot = checkpoint.thread_id.clone().map(|thread_id| {
            (
                thread_id,
                checkpoint.messages.clone(),
                checkpoint.state.clone(),
                checkpoint.metadata.clone(),
            )
        });
        events.extend(self.continue_run(checkpoint, token, sender, 1).await);
        assign_event_sequences(&mut events);
        events = self.persist_events(events).await;
        self.autowrite_memory("", &events, &request.run_id).await;
        if let Some((thread_id, messages, state, metadata)) = thread_snapshot {
            self.persist_thread(thread_id, messages, state, metadata)
                .await;
        }
        self.cancellations.lock().await.remove(&request.run_id);
        events
    }

    pub async fn cancel_run(&self, request: RunCancelRequest) -> Option<CoreEvent> {
        let token = self
            .cancellations
            .lock()
            .await
            .get(&request.run_id)
            .cloned()?;
        token.cancel();
        Some(self.error_event(
            &request.run_id,
            "run_cancel_requested",
            request.reason.as_deref().unwrap_or("Run cancelled"),
            false,
        ))
    }

    async fn run_inner(
        &self,
        run_id: String,
        request: RunStartRequest,
        token: CancellationToken,
        sender: Option<mpsc::Sender<CoreEvent>>,
    ) -> Vec<CoreEvent> {
        let mut messages = request.messages;
        let mut prompt_sections = Vec::new();
        if let Some(system_prompt) = &self.system_prompt {
            prompt_sections.push(system_prompt.clone());
        }
        prompt_sections.extend(self.skill_instructions.iter().cloned());
        if !prompt_sections.is_empty() {
            messages.insert(
                0,
                AgentMessage {
                    id: create_id("message"),
                    role: "system".into(),
                    content: vec![MessagePart::Text {
                        text: prompt_sections.join("\n\n"),
                    }],
                    created_at: now_iso(),
                },
            );
        }
        let checkpoint = RunCheckpoint {
            run_id: run_id.clone(),
            thread_id: request.thread_id.clone(),
            sequence: 0,
            run_started_at: Some(now_iso()),
            source_message_ids: None,
            messages,
            client_tools: request.client_tools,
            context_budget: request.context_budget,
            state: request.state.unwrap_or_default(),
            metadata: request.metadata,
            pending_tool_calls: Vec::new(),
            submitted_tool_results: Vec::new(),
            processed_tool_call_ids: Vec::new(),
            updated_at: now_iso(),
        };
        let started = self.started_event(&checkpoint);
        if let Some(sender) = &sender {
            let _ = sender.send(started.clone()).await;
        }
        let mut events = vec![started];
        events.extend(self.continue_run(checkpoint, token, sender, 1).await);
        events
    }

    async fn continue_run(
        &self,
        mut checkpoint: RunCheckpoint,
        token: CancellationToken,
        sender: Option<mpsc::Sender<CoreEvent>>,
        sequence_offset: i64,
    ) -> Vec<CoreEvent> {
        let mut collector = EventCollector::with_offset(sender, sequence_offset);
        loop {
            if token.is_cancelled() {
                collector
                    .push(self.finished_event(&checkpoint, RunFinishReason::Cancelled, None))
                    .await;
                return collector.into_events();
            }

            let model_call_id = create_id("model");
            collector
                .push(self.model_start_event(&checkpoint, &model_call_id))
                .await;
            let mut tools = self.list_tools().await;
            if let Some(client_tools) = &checkpoint.client_tools {
                tools.extend(client_tools.iter().cloned());
            }
            tools.retain(|tool| {
                self.policy_decision(ToolPolicyAction::Expose, &checkpoint, tool, None)
                    == ToolPolicyDecision::Allow
            });
            let input = ModelAdapterInput {
                run_id: checkpoint.run_id.clone(),
                thread_id: checkpoint.thread_id.clone(),
                messages: checkpoint.messages.clone(),
                tools,
                state: checkpoint.state.clone(),
                metadata: checkpoint.metadata.clone(),
            };
            let Ok(mut model_events) = self.adapter.run(input).await else {
                collector
                    .push(self.error_event(
                        &checkpoint.run_id,
                        "model_adapter_error",
                        "Model adapter failed to create a stream",
                        true,
                    ))
                    .await;
                return collector.into_events();
            };
            let mut provider_metadata = None;
            let mut saw_tool = false;
            let mut assistant_parts = Vec::new();
            let mut text_buffer = String::new();
            let mut reasoning_buffer = String::new();
            while let Some(model_event) = model_events.next().await {
                let model_event = match model_event {
                    Ok(model_event) => model_event,
                    Err(error) => {
                        collector
                            .push(self.error_event(
                                &checkpoint.run_id,
                                "model_adapter_error",
                                &error.to_string(),
                                true,
                            ))
                            .await;
                        return collector.into_events();
                    }
                };
                if token.is_cancelled() {
                    collector
                        .push(self.finished_event(&checkpoint, RunFinishReason::Cancelled, None))
                        .await;
                    return collector.into_events();
                }
                match model_event {
                    ModelEvent::ReasoningDelta { delta } => {
                        reasoning_buffer.push_str(&delta);
                        collector
                            .push(self.reasoning_event(&checkpoint, delta))
                            .await;
                    }
                    ModelEvent::TextStart { text_id } => {
                        collector
                            .push(self.text_start_event(&checkpoint, text_id))
                            .await
                    }
                    ModelEvent::TextDelta { text_id, delta } => {
                        text_buffer.push_str(&delta);
                        collector
                            .push(self.text_delta_event(&checkpoint, text_id, delta))
                            .await;
                    }
                    ModelEvent::TextEnd { text_id, text } => {
                        if let Some(text) = &text {
                            text_buffer = text.clone();
                        }
                        collector
                            .push(self.text_end_event(&checkpoint, text_id, text))
                            .await;
                    }
                    ModelEvent::StateDelta { delta } => {
                        for (key, value) in &delta {
                            checkpoint.state.insert(key.clone(), value.clone());
                        }
                        collector
                            .push(self.state_delta_event(&checkpoint, delta))
                            .await;
                    }
                    ModelEvent::ToolCall {
                        tool_call_id,
                        tool_id,
                        tool_name,
                        model_name,
                        args,
                    } => {
                        saw_tool = true;
                        let call_id = tool_call_id.unwrap_or_else(|| create_id("call"));
                        let definition = self
                            .find_tool(
                                &checkpoint,
                                tool_id.as_deref(),
                                &tool_name,
                                model_name.as_deref(),
                            )
                            .await;
                        let Some(tool) = definition else {
                            collector
                                .push(self.error_event(
                                    &checkpoint.run_id,
                                    "unknown_tool",
                                    &format!("Unknown tool: {tool_name}"),
                                    false,
                                ))
                                .await;
                            return collector.into_events();
                        };
                        let tool_id = tool.tool_id.clone().unwrap_or_else(|| create_id("tool"));
                        let model_name = tool
                            .model_name
                            .clone()
                            .unwrap_or_else(|| format!("server__{}", tool.name));
                        let envelope = ToolCallEnvelope {
                            run_id: checkpoint.run_id.clone(),
                            message_id: create_id("message"),
                            tool_call_id: call_id.clone(),
                            tool_id: tool_id.clone(),
                            tool_name: tool.name.clone(),
                            model_name: model_name.clone(),
                            tool_runtime: infer_tool_runtime(&tool.execution_policy),
                            execution_policy: tool.execution_policy.clone(),
                            timeout_ms: tool.timeout_ms,
                            args: args.clone(),
                            created_at: now_iso(),
                        };
                        let policy_decision = self.policy_decision(
                            ToolPolicyAction::Execute,
                            &checkpoint,
                            &tool,
                            Some(&args),
                        );
                        if policy_decision != ToolPolicyDecision::Allow {
                            let output = match policy_decision {
                                ToolPolicyDecision::Deny { code, reason } => {
                                    json!({"code": code, "message": reason})
                                }
                                ToolPolicyDecision::RequireConfirmation {
                                    code, reason, ..
                                } => {
                                    json!({"code": code.unwrap_or_else(|| "confirmation_required".into()), "message": reason})
                                }
                                ToolPolicyDecision::Allow => json!({}),
                            };
                            collector
                                .push(self.tool_result_event_with_error(
                                    &checkpoint,
                                    &envelope,
                                    output.clone(),
                                    true,
                                ))
                                .await;
                            checkpoint
                                .messages
                                .push(tool_message_from_parts(&envelope, output, true));
                            continue;
                        }
                        assistant_parts.push(MessagePart::ToolCall {
                            tool_call_id: call_id.clone(),
                            tool_id: Some(tool_id.clone()),
                            tool_name: tool.name.clone(),
                            model_name: Some(model_name.clone()),
                            args: args.clone(),
                            execution_policy: tool.execution_policy.clone(),
                        });
                        checkpoint.pending_tool_calls.push(envelope.clone());
                        collector
                            .push(self.tool_start_event(&checkpoint, &envelope))
                            .await;
                        collector
                            .push(self.tool_end_event(&checkpoint, &envelope))
                            .await;

                        if matches!(
                            tool.execution_policy,
                            ToolExecutionPolicy::ClientAuto
                                | ToolExecutionPolicy::ClientInteractive
                        ) {
                            checkpoint.sequence = collector.events.len() as i64;
                            if let Err(error) = self
                                .session_store
                                .save_checkpoint(&self.storage_scope, &checkpoint)
                                .await
                            {
                                collector
                                    .push(self.error_event(
                                        &checkpoint.run_id,
                                        "checkpoint_save_failed",
                                        &error.to_string(),
                                        true,
                                    ))
                                    .await;
                                return collector.into_events();
                            }
                            collector
                                .push(self.finished_event(
                                    &checkpoint,
                                    RunFinishReason::AwaitingClientTool,
                                    Some(call_id),
                                ))
                                .await;
                            return collector.into_events();
                        }

                        if matches!(tool.execution_policy, ToolExecutionPolicy::Server) {
                            let output = if let Err(error) = mido_protocol::validate_schema(
                                &tool.input_schema,
                                &Value::Object(envelope.args.clone()),
                                "tool input",
                            ) {
                                json!({"code": "tool_input_invalid", "message": error})
                            } else {
                                match self
                                    .execute_tool(&tool_id, args, &checkpoint, &envelope)
                                    .await
                                {
                                    Ok(output) => match mido_protocol::validate_schema(
                                        &tool.result_schema,
                                        &output,
                                        "tool output",
                                    ) {
                                        Ok(()) => output,
                                        Err(error) => {
                                            json!({"code": "tool_output_invalid", "message": error})
                                        }
                                    },
                                    Err(error) => {
                                        json!({"code": "tool_execution_error", "message": error.to_string()})
                                    }
                                }
                            };
                            let is_error = output.get("code").is_some();
                            collector
                                .push(self.tool_result_event_with_error(
                                    &checkpoint,
                                    &envelope,
                                    output.clone(),
                                    is_error,
                                ))
                                .await;
                            checkpoint
                                .messages
                                .push(tool_message_from_parts(&envelope, output, is_error));
                            checkpoint
                                .pending_tool_calls
                                .retain(|call| call.tool_call_id != call_id);
                        }
                    }
                    ModelEvent::Done {
                        provider_metadata: metadata,
                        ..
                    } => provider_metadata = metadata,
                    ModelEvent::Error {
                        code,
                        message,
                        retryable,
                        details,
                        ..
                    } => {
                        collector
                            .push(self.error_event_with_details(
                                &checkpoint.run_id,
                                &code,
                                &message,
                                retryable,
                                details,
                            ))
                            .await;
                        return collector.into_events();
                    }
                }
            }
            if !reasoning_buffer.is_empty() {
                assistant_parts.insert(
                    0,
                    MessagePart::Reasoning {
                        text: reasoning_buffer,
                    },
                );
            }
            if !text_buffer.is_empty() {
                assistant_parts.insert(0, MessagePart::Text { text: text_buffer });
            }
            if !assistant_parts.is_empty() {
                checkpoint.messages.push(AgentMessage {
                    id: create_id("message"),
                    role: "assistant".into(),
                    content: assistant_parts,
                    created_at: now_iso(),
                });
            }
            collector
                .push(self.model_end_event(&checkpoint, &model_call_id, provider_metadata))
                .await;
            if saw_tool {
                continue;
            }
            collector
                .push(self.finished_event(&checkpoint, RunFinishReason::Completed, None))
                .await;
            return collector.into_events();
        }
    }

    async fn persist_events(&self, mut events: Vec<CoreEvent>) -> Vec<CoreEvent> {
        let Some(event_store) = &self.event_store else {
            return events;
        };
        let mut failure = None;
        for event in &events {
            if let Err(error) = event_store.append_event(&self.storage_scope, event).await {
                failure = Some((event_run_id(event), error.to_string()));
                break;
            }
        }
        if let Some((run_id, message)) = failure {
            events.push(self.error_event(&run_id, "event_store_failed", &message, true));
        }
        events
    }

    async fn persist_thread(
        &self,
        thread_id: String,
        messages: Vec<AgentMessage>,
        state: JsonObject,
        metadata: Option<JsonObject>,
    ) {
        if let Some(thread_store) = &self.thread_store {
            let _ = thread_store
                .save_thread(
                    &self.storage_scope,
                    &ThreadSnapshot {
                        thread_id,
                        messages,
                        message_index: None,
                        state,
                        metadata,
                        updated_at: now_iso(),
                    },
                )
                .await;
        }
    }

    async fn autowrite_memory(&self, input: &str, events: &[CoreEvent], run_id: &str) {
        if !self.auto_write_memory {
            return;
        }
        let Some(store) = &self.memory_store else {
            return;
        };
        let output = events
            .iter()
            .filter_map(|event| match event {
                CoreEvent::TextDelta { delta, .. } => Some(delta.as_str()),
                _ => None,
            })
            .collect::<String>();
        let text = if input.is_empty() {
            output
        } else {
            format!("{input}\n{output}")
        };
        let candidates = crate::memory::extract_memory_candidates(&text, Some(run_id.into()));
        let mut guard = store.lock().await;
        crate::memory::apply_memory_autowrites(&mut guard, &candidates);
    }

    async fn find_tool(
        &self,
        checkpoint: &RunCheckpoint,
        tool_id: Option<&str>,
        name: &str,
        model_name: Option<&str>,
    ) -> Option<ToolDefinition> {
        if let Some(tool) = checkpoint.client_tools.as_ref().and_then(|tools| {
            tools.iter().find(|definition| {
                tool_id.is_some_and(|value| definition.tool_id.as_deref() == Some(value))
                    || (definition.name == name
                        && model_name
                            .is_none_or(|value| definition.model_name.as_deref() == Some(value)))
            })
        }) {
            return Some(tool.clone());
        }
        let tools = self.tools.read().await;
        tools.values().find_map(|registered| {
            let definition = &registered.definition;
            if tool_id.is_some_and(|value| definition.tool_id.as_deref() == Some(value))
                || (definition.name == name
                    && model_name
                        .is_none_or(|value| definition.model_name.as_deref() == Some(value)))
            {
                Some(definition.clone())
            } else {
                None
            }
        })
    }

    fn policy_decision(
        &self,
        action: ToolPolicyAction,
        checkpoint: &RunCheckpoint,
        tool: &ToolDefinition,
        args: Option<&JsonObject>,
    ) -> ToolPolicyDecision {
        self.tool_policy
            .as_ref()
            .map(|provider| {
                provider(ToolPolicyContext {
                    action,
                    run_id: checkpoint.run_id.clone(),
                    thread_id: checkpoint.thread_id.clone(),
                    tool: tool.clone(),
                    args: args.cloned(),
                    state: checkpoint.state.clone(),
                    metadata: checkpoint.metadata.clone(),
                })
            })
            .unwrap_or(ToolPolicyDecision::Allow)
    }

    async fn execute_tool(
        &self,
        tool_id: &str,
        args: JsonObject,
        checkpoint: &RunCheckpoint,
        call: &ToolCallEnvelope,
    ) -> Result<JsonValue, ToolExecutionError> {
        let handler = self
            .tools
            .read()
            .await
            .get(tool_id)
            .and_then(|tool| tool.handler.clone());
        let Some(handler) = handler else {
            return Err(ToolExecutionError::Failed(
                "Tool has no execution handler".into(),
            ));
        };
        handler(
            args,
            ToolExecutionContext {
                run_id: checkpoint.run_id.clone(),
                thread_id: checkpoint.thread_id.clone(),
                state: checkpoint.state.clone(),
                messages: checkpoint.messages.clone(),
                tool_call: Some(call.clone()),
            },
        )
        .await
    }

    fn next_base(&self, checkpoint: &RunCheckpoint) -> CoreEventBase {
        CoreEventBase {
            event_id: create_id("event"),
            sequence: checkpoint.sequence + 1,
            run_id: checkpoint.run_id.clone(),
            message_id: create_id("message"),
            timestamp: now_iso(),
            trace: None,
        }
    }

    fn started_event(&self, checkpoint: &RunCheckpoint) -> CoreEvent {
        CoreEvent::RunStarted {
            base: self.next_base(checkpoint),
            thread_id: checkpoint.thread_id.clone(),
        }
    }

    fn model_start_event(&self, checkpoint: &RunCheckpoint, model_call_id: &str) -> CoreEvent {
        CoreEvent::ModelCallStart {
            base: self.next_base(checkpoint),
            model_call_id: model_call_id.into(),
            provider: None,
            model: None,
        }
    }

    fn model_end_event(
        &self,
        checkpoint: &RunCheckpoint,
        model_call_id: &str,
        metadata: Option<ModelProviderMetadata>,
    ) -> CoreEvent {
        CoreEvent::ModelCallEnd {
            base: self.next_base(checkpoint),
            model_call_id: model_call_id.into(),
            status: ModelCallStatus::Completed,
            finish_reason: None,
            provider: metadata.as_ref().and_then(|item| item.provider.clone()),
            model: metadata.as_ref().and_then(|item| item.model.clone()),
            provider_request_id: metadata.as_ref().and_then(|item| item.request_id.clone()),
            usage: metadata.and_then(|item| item.usage),
        }
    }

    fn reasoning_event(&self, checkpoint: &RunCheckpoint, delta: String) -> CoreEvent {
        CoreEvent::ReasoningDelta {
            base: self.next_base(checkpoint),
            reasoning_id: create_id("reasoning"),
            delta,
        }
    }

    fn text_start_event(&self, checkpoint: &RunCheckpoint, text_id: Option<String>) -> CoreEvent {
        CoreEvent::TextStart {
            base: self.next_base(checkpoint),
            text_id: text_id.unwrap_or_else(|| create_id("text")),
            role: "assistant".into(),
        }
    }

    fn text_delta_event(
        &self,
        checkpoint: &RunCheckpoint,
        text_id: Option<String>,
        delta: String,
    ) -> CoreEvent {
        CoreEvent::TextDelta {
            base: self.next_base(checkpoint),
            text_id: text_id.unwrap_or_else(|| create_id("text")),
            delta,
        }
    }

    fn text_end_event(
        &self,
        checkpoint: &RunCheckpoint,
        text_id: Option<String>,
        text: Option<String>,
    ) -> CoreEvent {
        CoreEvent::TextEnd {
            base: self.next_base(checkpoint),
            text_id: text_id.unwrap_or_else(|| create_id("text")),
            text: text.unwrap_or_default(),
        }
    }

    fn state_delta_event(&self, checkpoint: &RunCheckpoint, delta: JsonObject) -> CoreEvent {
        CoreEvent::StateDelta {
            base: self.next_base(checkpoint),
            delta,
        }
    }

    fn tool_start_event(&self, checkpoint: &RunCheckpoint, call: &ToolCallEnvelope) -> CoreEvent {
        CoreEvent::ToolCallStart {
            base: self.next_base(checkpoint),
            tool_call_id: call.tool_call_id.clone(),
            tool_id: call.tool_id.clone(),
            tool_name: call.tool_name.clone(),
            model_name: call.model_name.clone(),
            tool_runtime: call.tool_runtime.clone(),
            execution_policy: call.execution_policy.clone(),
            timeout_ms: call.timeout_ms,
        }
    }

    fn tool_end_event(&self, checkpoint: &RunCheckpoint, call: &ToolCallEnvelope) -> CoreEvent {
        CoreEvent::ToolCallEnd {
            base: self.next_base(checkpoint),
            tool_call_id: call.tool_call_id.clone(),
            tool_id: call.tool_id.clone(),
            tool_name: call.tool_name.clone(),
            model_name: call.model_name.clone(),
            tool_runtime: call.tool_runtime.clone(),
            execution_policy: call.execution_policy.clone(),
            timeout_ms: call.timeout_ms,
            args: call.args.clone(),
        }
    }

    fn tool_result_event(
        &self,
        checkpoint: &RunCheckpoint,
        result: &ToolResultEnvelope,
    ) -> CoreEvent {
        self.tool_result_event_with_error(
            checkpoint,
            &ToolCallEnvelope {
                run_id: result.run_id.clone(),
                message_id: result.message_id.clone(),
                tool_call_id: result.tool_call_id.clone(),
                tool_id: result.tool_id.clone().unwrap_or_default(),
                tool_name: result.tool_name.clone(),
                model_name: result.model_name.clone().unwrap_or_default(),
                tool_runtime: mido_protocol::ToolRuntime::Client,
                execution_policy: ToolExecutionPolicy::ClientAuto,
                timeout_ms: None,
                args: JsonObject::new(),
                created_at: result.submitted_at.clone(),
            },
            result.output.clone(),
            result.is_error.unwrap_or(false),
        )
    }

    fn tool_result_event_with_error(
        &self,
        checkpoint: &RunCheckpoint,
        call: &ToolCallEnvelope,
        output: JsonValue,
        is_error: bool,
    ) -> CoreEvent {
        CoreEvent::ToolResult {
            base: self.next_base(checkpoint),
            tool_call_id: call.tool_call_id.clone(),
            tool_id: Some(call.tool_id.clone()),
            tool_name: call.tool_name.clone(),
            model_name: Some(call.model_name.clone()),
            tool_runtime: Some(call.tool_runtime.clone()),
            output,
            is_error: Some(is_error),
        }
    }

    fn finished_event(
        &self,
        checkpoint: &RunCheckpoint,
        reason: RunFinishReason,
        pending: Option<String>,
    ) -> CoreEvent {
        CoreEvent::RunFinished {
            base: self.next_base(checkpoint),
            finish_reason: reason,
            pending_tool_call_id: pending,
            pending_tool_call_ids: None,
        }
    }

    fn error_event(&self, run_id: &str, code: &str, message: &str, retryable: bool) -> CoreEvent {
        self.error_event_with_details(run_id, code, message, retryable, None)
    }

    fn error_event_with_details(
        &self,
        run_id: &str,
        code: &str,
        message: &str,
        retryable: bool,
        details: Option<JsonObject>,
    ) -> CoreEvent {
        CoreEvent::RunError {
            base: CoreEventBase {
                event_id: create_id("event"),
                sequence: 0,
                run_id: run_id.into(),
                message_id: create_id("message"),
                timestamp: now_iso(),
                trace: None,
            },
            error: RunError {
                code: code.into(),
                message: message.into(),
                retryable: Some(retryable),
                details,
            },
        }
    }
}

fn tool_message(result: &ToolResultEnvelope) -> AgentMessage {
    let mut content = Vec::new();
    content.push(mido_protocol::MessagePart::ToolResult {
        tool_call_id: result.tool_call_id.clone(),
        tool_id: result.tool_id.clone(),
        tool_name: result.tool_name.clone(),
        output: result.output.clone(),
        is_error: result.is_error,
    });
    AgentMessage {
        id: result.message_id.clone(),
        role: "tool".into(),
        content,
        created_at: result.submitted_at.clone(),
    }
}

fn tool_message_from_parts(
    call: &ToolCallEnvelope,
    output: JsonValue,
    is_error: bool,
) -> AgentMessage {
    AgentMessage {
        id: call.message_id.clone(),
        role: "tool".into(),
        content: vec![mido_protocol::MessagePart::ToolResult {
            tool_call_id: call.tool_call_id.clone(),
            tool_id: Some(call.tool_id.clone()),
            tool_name: call.tool_name.clone(),
            output,
            is_error: Some(is_error),
        }],
        created_at: now_iso(),
    }
}

fn assign_event_sequences(events: &mut [CoreEvent]) {
    for (index, event) in events.iter_mut().enumerate() {
        assign_event_sequence(event, (index + 1) as i64);
    }
}

fn assign_event_sequence(event: &mut CoreEvent, sequence: i64) {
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
        | CoreEvent::RunError { base, .. } => base.sequence = sequence,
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
    use crate::policy::{default_tool_policy, DefaultToolPolicyMode};
    use mido_protocol::{MessagePart, ToolExecutionPolicy};
    use mido_store::{
        EventStore, EventStoreQuery, FileSystemEventStore, FileSystemThreadStore, StorageScope,
        ThreadStore,
    };
    use tempfile::tempdir;
    use tokio::sync::Mutex as TokioMutex;

    struct ScriptedAdapter {
        scripts: Mutex<Vec<Vec<ModelEvent>>>,
    }

    #[async_trait]
    impl ModelAdapter for ScriptedAdapter {
        async fn run(
            &self,
            _input: ModelAdapterInput,
        ) -> Result<ModelEventStream, ModelAdapterError> {
            Ok(Box::pin(futures_util::stream::iter(
                self.scripts.lock().await.remove(0).into_iter().map(Ok),
            )))
        }
    }

    fn request() -> RunStartRequest {
        RunStartRequest {
            run_id: Some("run-test".into()),
            thread_id: None,
            messages: vec![AgentMessage {
                id: "user-1".into(),
                role: "user".into(),
                content: vec![MessagePart::Text {
                    text: "hello".into(),
                }],
                created_at: "2026-12-05T00:00:00.000Z".into(),
            }],
            client_tools: None,
            context_budget: None,
            state: None,
            metadata: None,
        }
    }

    #[tokio::test]
    async fn runs_text_only_model_output() {
        let adapter = Arc::new(ScriptedAdapter {
            scripts: Mutex::new(vec![vec![
                ModelEvent::TextDelta {
                    text_id: Some("text-1".into()),
                    delta: "Hello".into(),
                },
                ModelEvent::Done {
                    finish_reason: Some("stop".into()),
                    provider_metadata: None,
                },
            ]]),
        });
        let runner = AgentRunner::new(adapter);
        let events = runner.run(request()).await;
        assert!(matches!(events.first(), Some(CoreEvent::RunStarted { .. })));
        assert!(events
            .iter()
            .any(|event| matches!(event, CoreEvent::TextDelta { .. })));
        assert!(matches!(
            events.last(),
            Some(CoreEvent::RunFinished {
                finish_reason: RunFinishReason::Completed,
                ..
            })
        ));
    }

    #[tokio::test]
    async fn pauses_for_client_tool_and_resumes() {
        let adapter = Arc::new(ScriptedAdapter {
            scripts: Mutex::new(vec![
                vec![ModelEvent::ToolCall {
                    tool_call_id: Some("call-1".into()),
                    tool_id: None,
                    tool_name: "approve".into(),
                    model_name: None,
                    args: JsonObject::new(),
                }],
                vec![
                    ModelEvent::TextDelta {
                        text_id: Some("text-2".into()),
                        delta: "Done".into(),
                    },
                    ModelEvent::Done {
                        finish_reason: Some("stop".into()),
                        provider_metadata: None,
                    },
                ],
            ]),
        });
        let runner = AgentRunner::new(adapter);
        runner
            .register_tool(RegisteredTool {
                definition: ToolDefinition {
                    tool_id: None,
                    name: "approve".into(),
                    model_name: None,
                    description: "Approve".into(),
                    input_schema: json!({"type":"object"}),
                    result_schema: json!({"type":"object"}),
                    execution_policy: ToolExecutionPolicy::ClientInteractive,
                    timeout_ms: None,
                    metadata: None,
                },
                handler: None,
            })
            .await;
        let initial = runner.run(request()).await;
        assert!(matches!(
            initial.last(),
            Some(CoreEvent::RunFinished {
                finish_reason: RunFinishReason::AwaitingClientTool,
                ..
            })
        ));
        let resumed = runner
            .resume(RunResumeRequest {
                run_id: "run-test".into(),
                tool_result: ToolResultEnvelope {
                    run_id: "run-test".into(),
                    message_id: "message-1".into(),
                    tool_call_id: "call-1".into(),
                    tool_id: None,
                    tool_name: "approve".into(),
                    model_name: None,
                    output: json!({"approved":true}),
                    submitted_at: now_iso(),
                    is_error: None,
                },
                state_delta: None,
            })
            .await;
        assert!(resumed
            .iter()
            .any(|event| matches!(event, CoreEvent::ToolResult { .. })));
        assert!(matches!(
            resumed.last(),
            Some(CoreEvent::RunFinished {
                finish_reason: RunFinishReason::Completed,
                ..
            })
        ));
    }

    #[tokio::test]
    async fn executes_server_tools_and_assigns_monotonic_sequences() {
        let adapter = Arc::new(ScriptedAdapter {
            scripts: Mutex::new(vec![
                vec![
                    ModelEvent::ToolCall {
                        tool_call_id: Some("call-1".into()),
                        tool_id: None,
                        tool_name: "double".into(),
                        model_name: None,
                        args: serde_json::from_value(json!({"value": 4})).expect("object"),
                    },
                    ModelEvent::Done {
                        finish_reason: Some("tool_calls".into()),
                        provider_metadata: None,
                    },
                ],
                vec![
                    ModelEvent::TextDelta {
                        text_id: Some("text-2".into()),
                        delta: "8".into(),
                    },
                    ModelEvent::Done {
                        finish_reason: Some("stop".into()),
                        provider_metadata: None,
                    },
                ],
            ]),
        });
        let runner = AgentRunner::new(adapter);
        runner
            .register_tool(RegisteredTool {
                definition: ToolDefinition {
                    tool_id: None,
                    name: "double".into(),
                    model_name: None,
                    description: "Double".into(),
                    input_schema: json!({"type":"object", "required":["value"]}),
                    result_schema: json!({"type":"number"}),
                    execution_policy: ToolExecutionPolicy::Server,
                    timeout_ms: None,
                    metadata: None,
                },
                handler: Some(Arc::new(|args, _context| {
                    Box::pin(async move {
                        Ok(json!(
                            args.get("value")
                                .and_then(|value| value.as_i64())
                                .unwrap_or_default()
                                * 2
                        ))
                    })
                })),
            })
            .await;
        let events = runner.run(request()).await;
        let sequences = events
            .iter()
            .map(|event| match event {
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
                | CoreEvent::RunError { base, .. } => base.sequence,
            })
            .collect::<Vec<_>>();
        assert_eq!(sequences, (1..=sequences.len() as i64).collect::<Vec<_>>());
        assert!(events.iter().any(|event| matches!(event, CoreEvent::ToolResult { output, is_error: Some(false), .. } if output == &json!(8))));
    }

    #[test]
    fn default_policy_denies_destructive_server_tools() {
        let policy = default_tool_policy(DefaultToolPolicyMode::Balanced);
        let tool = ToolDefinition {
            tool_id: None,
            name: "delete".into(),
            model_name: None,
            description: "Delete".into(),
            input_schema: json!({"type":"object"}),
            result_schema: json!({"type":"object"}),
            execution_policy: ToolExecutionPolicy::Server,
            timeout_ms: None,
            metadata: Some(
                json!({"policy":{"risk":"destructive","effects":["delete"]}})
                    .as_object()
                    .cloned()
                    .expect("object"),
            ),
        };
        let decision = policy(crate::policy::ToolPolicyContext {
            action: crate::policy::ToolPolicyAction::Expose,
            run_id: "run-1".into(),
            thread_id: None,
            tool,
            args: None,
            state: JsonObject::new(),
            metadata: None,
        });
        assert!(matches!(
            decision,
            crate::policy::ToolPolicyDecision::Deny { .. }
        ));
    }

    #[tokio::test]
    async fn persists_run_events_through_event_store() {
        let adapter = Arc::new(ScriptedAdapter {
            scripts: Mutex::new(vec![vec![
                ModelEvent::TextDelta {
                    text_id: Some("text-1".into()),
                    delta: "Stored".into(),
                },
                ModelEvent::Done {
                    finish_reason: Some("stop".into()),
                    provider_metadata: None,
                },
            ]]),
        });
        let dir = tempdir().expect("tempdir");
        let store = FileSystemEventStore::new(dir.path());
        let runner = AgentRunner::new(adapter)
            .with_storage_scope(StorageScope {
                segments: vec!["test".into()],
            })
            .with_event_store(store.clone());
        runner.run(request()).await;
        let events = store
            .load_events(
                &StorageScope {
                    segments: vec!["test".into()],
                },
                &EventStoreQuery {
                    run_id: "run-test".into(),
                    after_sequence: None,
                    limit: None,
                },
            )
            .await
            .expect("load events");
        assert!(events
            .iter()
            .any(|event| matches!(event, CoreEvent::TextDelta { delta, .. } if delta == "Stored")));
    }

    #[tokio::test]
    async fn persists_thread_snapshot_when_thread_store_is_configured() {
        let adapter = Arc::new(ScriptedAdapter {
            scripts: Mutex::new(vec![vec![ModelEvent::Done {
                finish_reason: Some("stop".into()),
                provider_metadata: None,
            }]]),
        });
        let dir = tempdir().expect("tempdir");
        let store = FileSystemThreadStore::new(dir.path());
        let runner = AgentRunner::new(adapter).with_thread_store(store.clone());
        let mut request = request();
        request.thread_id = Some("thread-1".into());
        runner.run(request).await;
        let snapshot = store
            .load_thread(
                &StorageScope {
                    segments: vec!["default".into()],
                },
                "thread-1",
            )
            .await
            .expect("load thread")
            .expect("thread");
        assert_eq!(snapshot.snapshot.thread_id, "thread-1");
        assert_eq!(snapshot.snapshot.messages.len(), 1);
    }

    #[tokio::test]
    async fn toolkit_memory_tools_register_and_write_entries() {
        let store = Arc::new(TokioMutex::new(mido_toolkit::InMemoryMemoryStore::default()));
        let tools = crate::toolkit::create_memory_tools(Arc::clone(&store));
        let write = tools
            .iter()
            .find(|tool| tool.definition.name == "memory_write")
            .expect("memory_write");
        let handler = write.handler.as_ref().expect("handler");
        let output = handler(
            serde_json::from_value(
                json!({"scope":"user","text":"prefers Rust","reason":"explicit"}),
            )
            .expect("args"),
            ToolExecutionContext {
                run_id: "run-1".into(),
                thread_id: None,
                state: JsonObject::new(),
                messages: Vec::new(),
                tool_call: None,
            },
        )
        .await
        .expect("write");
        assert_eq!(
            output.get("scope").and_then(|value| value.as_str()),
            Some("user")
        );
        assert_eq!(store.lock().await.list_scopes(), vec!["user"]);
    }

    #[tokio::test]
    async fn autowrites_explicit_memory_candidates_after_run() {
        let adapter = Arc::new(ScriptedAdapter {
            scripts: Mutex::new(vec![vec![
                ModelEvent::TextDelta {
                    text_id: Some("text-1".into()),
                    delta: "I prefer Rust".into(),
                },
                ModelEvent::Done {
                    finish_reason: Some("stop".into()),
                    provider_metadata: None,
                },
            ]]),
        });
        let memory = Arc::new(TokioMutex::new(mido_toolkit::InMemoryMemoryStore::default()));
        let runner = AgentRunner::new(adapter)
            .with_memory_store(Arc::clone(&memory))
            .with_auto_write_memory(true);
        runner.run(request()).await;
        assert_eq!(memory.lock().await.list_scopes(), vec!["user"]);
    }
}
