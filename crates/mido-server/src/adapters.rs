use crate::{ModelAdapter, ModelAdapterError, ModelAdapterInput, ModelEvent, ModelEventStream};
use async_stream::try_stream;
use async_trait::async_trait;
use futures_util::StreamExt;
use mido_protocol::{AgentMessage, MessagePart, ModelProviderMetadata, ModelUsage, ToolDefinition};
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct OpenAiCompatibleOptions {
    pub api_key: String,
    pub model: String,
    pub base_url: String,
    pub temperature: Option<f64>,
}

impl OpenAiCompatibleOptions {
    pub fn new(api_key: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            model: model.into(),
            base_url: "https://api.openai.com/v1".into(),
            temperature: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct OpenAiCompatibleAdapter {
    client: reqwest::Client,
    options: OpenAiCompatibleOptions,
}

impl OpenAiCompatibleAdapter {
    pub fn new(options: OpenAiCompatibleOptions) -> Self {
        Self {
            client: reqwest::Client::new(),
            options,
        }
    }
    pub fn with_client(options: OpenAiCompatibleOptions, client: reqwest::Client) -> Self {
        Self { client, options }
    }
}

#[async_trait]
impl ModelAdapter for OpenAiCompatibleAdapter {
    async fn run(&self, input: ModelAdapterInput) -> Result<ModelEventStream, ModelAdapterError> {
        let url = format!(
            "{}/chat/completions",
            self.options.base_url.trim_end_matches('/')
        );
        let request = build_openai_compatible_request(&input, &self.options);
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&format!("Bearer {}", self.options.api_key))
                .map_err(|error| ModelAdapterError::Failed(error.to_string()))?,
        );
        let response = self
            .client
            .post(url)
            .headers(headers)
            .json(&request)
            .send()
            .await
            .map_err(|error| ModelAdapterError::Failed(error.to_string()))?;
        if !response.status().is_success() {
            return Err(ModelAdapterError::Failed(format!(
                "provider returned {}: {}",
                response.status(),
                response.text().await.unwrap_or_default()
            )));
        }
        let stream = response.bytes_stream();
        let model = self.options.model.clone();
        Ok(Box::pin(try_stream! {
            let mut parser = OpenAiSseParser::default();
            futures_util::pin_mut!(stream);
            while let Some(chunk) = stream.next().await {
                let chunk = chunk.map_err(|error| ModelAdapterError::Failed(error.to_string()))?;
                for event in parser.push(&chunk) {
                    yield event;
                }
            }
            for event in parser.finish(&model) {
                yield event;
            }
        }))
    }
}

#[derive(Clone, Debug)]
pub struct OpenAiResponsesOptions {
    pub api_key: String,
    pub model: String,
    pub base_url: String,
}

impl OpenAiResponsesOptions {
    pub fn new(api_key: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            model: model.into(),
            base_url: "https://api.openai.com/v1".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct OpenAiResponsesAdapter {
    client: reqwest::Client,
    options: OpenAiResponsesOptions,
}

impl OpenAiResponsesAdapter {
    pub fn new(options: OpenAiResponsesOptions) -> Self {
        Self {
            client: reqwest::Client::new(),
            options,
        }
    }
}

#[async_trait]
impl ModelAdapter for OpenAiResponsesAdapter {
    async fn run(&self, input: ModelAdapterInput) -> Result<ModelEventStream, ModelAdapterError> {
        let url = format!("{}/responses", self.options.base_url.trim_end_matches('/'));
        let request = json!({ "model": self.options.model, "stream": true, "input": input.messages.iter().map(message_to_openai).collect::<Vec<_>>(), "tools": if input.tools.is_empty() { Value::Null } else { Value::Array(input.tools.iter().map(tool_to_openai).collect()) } });
        let response = self
            .client
            .post(url)
            .bearer_auth(&self.options.api_key)
            .json(&request)
            .send()
            .await
            .map_err(|error| ModelAdapterError::Failed(error.to_string()))?;
        if !response.status().is_success() {
            return Err(ModelAdapterError::Failed(format!(
                "OpenAI Responses returned {}: {}",
                response.status(),
                response.text().await.unwrap_or_default()
            )));
        }
        let stream = response.bytes_stream();
        let model = self.options.model.clone();
        Ok(Box::pin(try_stream! {
            let mut parser = OpenAiResponsesParser::default();
            futures_util::pin_mut!(stream);
            while let Some(chunk) = stream.next().await {
                let chunk = chunk.map_err(|error| ModelAdapterError::Failed(error.to_string()))?;
                for event in parser.push(&chunk) { yield event; }
            }
            for event in parser.finish(&model) { yield event; }
        }))
    }
}

#[derive(Default)]
struct OpenAiResponsesParser {
    buffer: String,
    text_id: Option<String>,
    text_buffer: String,
    text_started: bool,
    calls: HashMap<String, PendingResponseCall>,
    usage: Option<ModelUsage>,
    finish_reason: Option<String>,
}

#[derive(Default)]
struct PendingResponseCall {
    id: String,
    name: String,
    arguments: String,
}

impl OpenAiResponsesParser {
    fn push(&mut self, bytes: &[u8]) -> Vec<ModelEvent> {
        self.buffer.push_str(&String::from_utf8_lossy(bytes));
        let mut events = Vec::new();
        while let Some(index) = self.buffer.find('\n') {
            let line = self.buffer[..index].trim_end_matches('\r').to_string();
            self.buffer.drain(..=index);
            if let Some(data) = line.strip_prefix("data: ") {
                events.extend(self.parse_data(data));
            }
        }
        events
    }

    fn parse_data(&mut self, data: &str) -> Vec<ModelEvent> {
        let Ok(value) = serde_json::from_str::<Value>(data) else {
            return Vec::new();
        };
        let event_type = value
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        match event_type {
            "response.output_text.delta" => {
                let delta = value
                    .get("delta")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let text_id = self
                    .text_id
                    .get_or_insert_with(|| "response-text".into())
                    .clone();
                let mut events = Vec::new();
                if !self.text_started {
                    self.text_started = true;
                    events.push(ModelEvent::TextStart {
                        text_id: Some(text_id.clone()),
                    });
                }
                self.text_buffer.push_str(delta);
                events.push(ModelEvent::TextDelta {
                    text_id: Some(text_id),
                    delta: delta.into(),
                });
                events
            }
            "response.output_text.done" => {
                if let Some(text) = value.get("text").and_then(Value::as_str) {
                    self.text_buffer = text.into();
                }
                Vec::new()
            }
            "response.function_call_arguments.delta" => {
                let key = value
                    .get("item_id")
                    .or_else(|| value.get("call_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("call")
                    .into();
                let call = self.calls.entry(key).or_default();
                if let Some(id) = value.get("call_id").and_then(Value::as_str) {
                    call.id = id.into();
                }
                if let Some(name) = value.get("name").and_then(Value::as_str) {
                    call.name = name.into();
                }
                if let Some(delta) = value.get("delta").and_then(Value::as_str) {
                    call.arguments.push_str(delta);
                }
                Vec::new()
            }
            "response.function_call_arguments.done" => {
                let key = value
                    .get("item_id")
                    .or_else(|| value.get("call_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("call");
                let call = self.calls.entry(key.into()).or_default();
                if let Some(arguments) = value.get("arguments").and_then(Value::as_str) {
                    call.arguments = arguments.into();
                }
                Vec::new()
            }
            "response.output_item.added" => {
                let item = value.get("item");
                if item
                    .and_then(|item| item.get("type"))
                    .and_then(Value::as_str)
                    == Some("function_call")
                {
                    let key = item
                        .and_then(|item| item.get("id"))
                        .and_then(Value::as_str)
                        .unwrap_or("call")
                        .to_string();
                    let call = self.calls.entry(key).or_default();
                    call.id = item
                        .and_then(|item| item.get("call_id"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .into();
                    call.name = item
                        .and_then(|item| item.get("name"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .into();
                }
                Vec::new()
            }
            "response.completed" => {
                let response = value.get("response");
                if let Some(usage) = response.and_then(|value| value.get("usage")) {
                    self.usage = Some(ModelUsage {
                        input_tokens: usage.get("input_tokens").and_then(Value::as_f64),
                        output_tokens: usage.get("output_tokens").and_then(Value::as_f64),
                        total_tokens: usage.get("total_tokens").and_then(Value::as_f64),
                    });
                }
                self.finish_reason = Some("completed".into());
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn finish(&mut self, model: &str) -> Vec<ModelEvent> {
        let mut events = Vec::new();
        if self.text_started {
            events.push(ModelEvent::TextEnd {
                text_id: self.text_id.clone(),
                text: Some(self.text_buffer.clone()),
            });
        }
        for (index, call) in self.calls.values().enumerate() {
            let args = serde_json::from_str::<Value>(&call.arguments)
                .ok()
                .and_then(|value| value.as_object().cloned())
                .unwrap_or_default();
            events.push(ModelEvent::ToolCall {
                tool_call_id: Some(if call.id.is_empty() {
                    format!("response-call-{index}")
                } else {
                    call.id.clone()
                }),
                tool_id: None,
                tool_name: call.name.clone(),
                model_name: Some(model.into()),
                args,
            });
        }
        events.push(ModelEvent::Done {
            finish_reason: self.finish_reason.clone(),
            provider_metadata: Some(ModelProviderMetadata {
                provider: Some("openai".into()),
                model: Some(model.into()),
                request_id: None,
                usage: self.usage.clone(),
                raw_finish_reason: self.finish_reason.clone(),
            }),
        });
        events
    }
}

pub fn build_openai_compatible_request(
    input: &ModelAdapterInput,
    options: &OpenAiCompatibleOptions,
) -> Value {
    json!({
        "model": options.model,
        "stream": true,
        "messages": input.messages.iter().map(message_to_openai).collect::<Vec<_>>(),
        "tools": if input.tools.is_empty() { Value::Null } else { Value::Array(input.tools.iter().map(tool_to_openai).collect()) },
        "tool_choice": if input.tools.is_empty() { Value::Null } else { Value::String("auto".into()) },
        "temperature": options.temperature,
    })
}

fn message_to_openai(message: &AgentMessage) -> Value {
    let content = message
        .content
        .iter()
        .filter_map(|part| match part {
            MessagePart::Text { text } => Some(Value::String(text.clone())),
            MessagePart::Reasoning { .. } => None,
            MessagePart::ToolResult { output, .. } => Some(Value::String(output.to_string())),
            MessagePart::ToolCall { .. } => None,
        })
        .collect::<Vec<_>>();
    json!({ "role": message.role, "content": if content.len() == 1 { content.into_iter().next().unwrap_or(Value::Null) } else { Value::Array(content) } })
}

fn tool_to_openai(tool: &ToolDefinition) -> Value {
    json!({ "type": "function", "function": { "name": tool.model_name.clone().unwrap_or_else(|| tool.name.clone()), "description": tool.description, "parameters": tool.input_schema } })
}

#[derive(Default)]
struct OpenAiSseParser {
    buffer: String,
    text_started: bool,
    text_id: Option<String>,
    text_buffer: String,
    reasoning_buffer: String,
    tool_calls: Vec<PendingToolCall>,
    usage: Option<ModelUsage>,
    finish_reason: Option<String>,
}

#[derive(Default)]
struct PendingToolCall {
    id: String,
    name: String,
    arguments: String,
}

impl OpenAiSseParser {
    fn push(&mut self, bytes: &[u8]) -> Vec<ModelEvent> {
        self.buffer.push_str(&String::from_utf8_lossy(bytes));
        let mut events = Vec::new();
        while let Some(index) = self.buffer.find('\n') {
            let line = self.buffer[..index].trim_end_matches('\r').to_string();
            self.buffer.drain(..=index);
            if let Some(data) = line.strip_prefix("data: ") {
                events.extend(self.parse_data(data));
            }
        }
        events
    }

    fn parse_data(&mut self, data: &str) -> Vec<ModelEvent> {
        if data == "[DONE]" {
            return Vec::new();
        }
        let Ok(value) = serde_json::from_str::<Value>(data) else {
            return Vec::new();
        };
        if let Some(usage) = value.get("usage") {
            self.usage = Some(ModelUsage {
                input_tokens: usage.get("prompt_tokens").and_then(Value::as_f64),
                output_tokens: usage.get("completion_tokens").and_then(Value::as_f64),
                total_tokens: usage.get("total_tokens").and_then(Value::as_f64),
            });
        }
        let choice = value
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|choices| choices.first());
        let Some(choice) = choice else {
            return Vec::new();
        };
        if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
            self.finish_reason = Some(reason.into());
        }
        let delta = choice.get("delta");
        let mut events = Vec::new();
        if let Some(content) = delta
            .and_then(|delta| delta.get("content"))
            .and_then(Value::as_str)
        {
            let text_id = self
                .text_id
                .get_or_insert_with(|| "text-provider".into())
                .clone();
            if !self.text_started {
                self.text_started = true;
                events.push(ModelEvent::TextStart {
                    text_id: Some(text_id.clone()),
                });
            }
            self.text_buffer.push_str(content);
            events.push(ModelEvent::TextDelta {
                text_id: Some(text_id),
                delta: content.into(),
            });
        }
        if let Some(reasoning) = delta
            .and_then(|delta| delta.get("reasoning_content"))
            .and_then(Value::as_str)
        {
            self.reasoning_buffer.push_str(reasoning);
            events.push(ModelEvent::ReasoningDelta {
                delta: reasoning.into(),
            });
        }
        if let Some(tool_calls) = delta
            .and_then(|delta| delta.get("tool_calls"))
            .and_then(Value::as_array)
        {
            for tool_call in tool_calls {
                let index = tool_call.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                while self.tool_calls.len() <= index {
                    self.tool_calls.push(PendingToolCall::default());
                }
                let current = &mut self.tool_calls[index];
                if let Some(id) = tool_call.get("id").and_then(Value::as_str) {
                    current.id = id.into();
                }
                if let Some(function) = tool_call.get("function") {
                    if let Some(name) = function.get("name").and_then(Value::as_str) {
                        current.name.push_str(name);
                    }
                    if let Some(arguments) = function.get("arguments").and_then(Value::as_str) {
                        current.arguments.push_str(arguments);
                    }
                }
            }
        }
        events
    }

    fn finish(&mut self, model: &str) -> Vec<ModelEvent> {
        let mut events = Vec::new();
        if self.text_started {
            events.push(ModelEvent::TextEnd {
                text_id: self.text_id.clone(),
                text: Some(self.text_buffer.clone()),
            });
        }
        for (index, tool) in self.tool_calls.iter().enumerate() {
            let args = serde_json::from_str::<Value>(&tool.arguments)
                .ok()
                .and_then(|value| value.as_object().cloned())
                .unwrap_or_default();
            events.push(ModelEvent::ToolCall {
                tool_call_id: (!tool.id.is_empty())
                    .then(|| tool.id.clone())
                    .or_else(|| Some(format!("tool-{index}"))),
                tool_id: None,
                tool_name: tool.name.clone(),
                model_name: Some(model.into()),
                args,
            });
        }
        events.push(ModelEvent::Done {
            finish_reason: self.finish_reason.clone(),
            provider_metadata: Some(ModelProviderMetadata {
                provider: Some("openai-compatible".into()),
                model: Some(model.into()),
                request_id: None,
                usage: self.usage.clone(),
                raw_finish_reason: self.finish_reason.clone(),
            }),
        });
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_split_openai_sse_text_and_tool_call() {
        let mut parser = OpenAiSseParser::default();
        let mut events = parser.push(
            b"data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"},\"finish_reason\":null}]}\n",
        );
        events.extend(parser.push(b"data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call-1\",\"function\":{\"name\":\"lookup\",\"arguments\":\"{\\\"x\\\":1}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n"));
        events.extend(parser.finish("demo"));
        assert!(events
            .iter()
            .any(|event| matches!(event, ModelEvent::TextDelta { delta, .. } if delta == "Hi")));
        assert!(events.iter().any(
            |event| matches!(event, ModelEvent::ToolCall { tool_name, .. } if tool_name == "lookup")
        ));
        assert!(events
            .iter()
            .any(|event| matches!(event, ModelEvent::Done { .. })));
    }

    #[test]
    fn parses_openai_responses_events() {
        let mut parser = OpenAiResponsesParser::default();
        let events =
            parser.push(b"data: {\"type\":\"response.output_text.delta\",\"delta\":\"Hello\"}\n");
        assert!(events
            .iter()
            .any(|event| matches!(event, ModelEvent::TextDelta { delta, .. } if delta == "Hello")));
        parser.push(b"data: {\"type\":\"response.output_item.added\",\"item\":{\"id\":\"item-1\",\"type\":\"function_call\",\"call_id\":\"call-1\",\"name\":\"lookup\"}}\n");
        parser.push(b"data: {\"type\":\"response.function_call_arguments.delta\",\"item_id\":\"item-1\",\"delta\":\"{\\\"x\\\":1}\"}\n");
        let events = parser.finish("demo");
        assert!(events.iter().any(
            |event| matches!(event, ModelEvent::ToolCall { tool_name, .. } if tool_name == "lookup")
        ));
    }
}
