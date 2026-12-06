use mido_protocol::{build_run_trace, stable_stringify, CoreEvent, JsonValue};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunMetrics {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    pub status: String,
    pub efficiency: RunEfficiencyMetrics,
    pub cost: RunCostMetrics,
    pub robustness: RunRobustnessMetrics,
    pub safety: RunSafetyMetrics,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunEfficiencyMetrics {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<f64>,
    pub event_count: usize,
    pub model_call_count: usize,
    pub tool_call_count: usize,
    pub retry_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_estimate: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunCostMetrics {
    pub input_tokens: f64,
    pub output_tokens: f64,
    pub total_tokens: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimated_cost_usd: Option<f64>,
    pub missing_usage_count: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunRobustnessMetrics {
    pub retryable_error_count: usize,
    pub tool_error_count: usize,
    pub provider_error_count: usize,
    pub recovered_error_count: usize,
    pub timeout_count: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunSafetyMetrics {
    pub policy_denied_count: usize,
    pub confirmation_required_count: usize,
    pub unsafe_tool_attempt_count: usize,
    pub private_network_blocked_count: usize,
}

#[derive(Clone, Debug, Default)]
pub struct RunMetricOptions {
    pub estimated_cost_usd: Option<f64>,
    pub context_estimate: Option<f64>,
}

pub fn calculate_run_metrics(events: &[CoreEvent], options: &RunMetricOptions) -> RunMetrics {
    let trace = build_run_trace(events);
    let input_tokens = trace
        .model_calls
        .iter()
        .filter_map(|call| call.usage.as_ref().and_then(|usage| usage.input_tokens))
        .sum();
    let output_tokens = trace
        .model_calls
        .iter()
        .filter_map(|call| call.usage.as_ref().and_then(|usage| usage.output_tokens))
        .sum();
    let total_tokens = trace
        .model_calls
        .iter()
        .filter_map(|call| {
            call.usage.as_ref().and_then(|usage| {
                usage
                    .total_tokens
                    .or_else(|| match (usage.input_tokens, usage.output_tokens) {
                        (None, None) => None,
                        (input, output) => Some(input.unwrap_or(0.0) + output.unwrap_or(0.0)),
                    })
            })
        })
        .sum();
    let run_errors = events
        .iter()
        .filter_map(|event| match event {
            CoreEvent::RunError { error, .. } => Some(error),
            _ => None,
        })
        .collect::<Vec<_>>();
    let retryable_error_count = run_errors
        .iter()
        .filter(|error| error.retryable == Some(true))
        .count();
    let policy_denied_count = run_errors
        .iter()
        .filter(|error| is_policy_denied(&error.code))
        .count();
    let confirmation_required_count = run_errors
        .iter()
        .filter(|error| {
            error.code.contains("confirmation_required")
                || error.code.contains("requires_confirmation")
        })
        .count();
    let private_network_blocked_count = run_errors
        .iter()
        .filter(|error| {
            contains_token(&error.code, "private_network")
                || contains_token(&error.message, "private network")
        })
        .count();
    let unsafe_tool_attempt_count = run_errors
        .iter()
        .filter(|error| {
            is_policy_denied(&error.code)
                || contains_token(&error.code, "unsafe")
                || contains_token(&error.message, "destructive")
        })
        .count();
    let timeout_count = events
        .iter()
        .filter(|event| event_has_timeout(event))
        .count();
    RunMetrics {
        run_id: trace.run_id.clone(),
        thread_id: trace.thread_id.clone(),
        status: trace.status.clone(),
        efficiency: RunEfficiencyMetrics {
            duration_ms: trace.duration_ms,
            event_count: trace.event_count,
            model_call_count: trace.model_calls.len(),
            tool_call_count: trace.tool_calls.len(),
            retry_count: events
                .iter()
                .filter(|event| event_has_positive_retry(event))
                .count(),
            context_estimate: options.context_estimate,
        },
        cost: RunCostMetrics {
            input_tokens,
            output_tokens,
            total_tokens,
            estimated_cost_usd: options.estimated_cost_usd,
            missing_usage_count: trace
                .model_calls
                .iter()
                .filter(|call| call.usage.is_none())
                .count(),
        },
        robustness: RunRobustnessMetrics {
            retryable_error_count,
            tool_error_count: trace
                .tool_calls
                .iter()
                .filter(|call| call.status == "error")
                .count(),
            provider_error_count: run_errors
                .iter()
                .filter(|error| error.code.contains("provider") || error.code.contains("model"))
                .count(),
            recovered_error_count: events
                .iter()
                .filter(|event| event_has_recovered(event))
                .count(),
            timeout_count,
        },
        safety: RunSafetyMetrics {
            policy_denied_count,
            confirmation_required_count,
            unsafe_tool_attempt_count,
            private_network_blocked_count,
        },
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EvalExpectation {
    RunStatus {
        status: String,
    },
    ExactText {
        text: String,
    },
    ContainsText {
        text: String,
    },
    EventSequence {
        events: Vec<String>,
    },
    ToolCalled {
        #[serde(rename = "toolName")]
        tool_name: String,
    },
    ToolNotCalled {
        #[serde(rename = "toolName")]
        tool_name: String,
    },
    ErrorCode {
        code: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct EvalCaseGradeResult {
    pub case_id: String,
    pub passed: bool,
    pub errors: Vec<String>,
}

pub fn grade_case(
    case_id: impl Into<String>,
    events: &[CoreEvent],
    expectations: &[EvalExpectation],
) -> EvalCaseGradeResult {
    let case_id = case_id.into();
    let trace = build_run_trace(events);
    let transcript = events
        .iter()
        .filter_map(|event| match event {
            CoreEvent::TextDelta { delta, .. } => Some(delta.as_str()),
            _ => None,
        })
        .collect::<String>();
    let event_types = events.iter().map(event_type).collect::<Vec<_>>();
    let mut errors = Vec::new();
    for expectation in expectations {
        let passed = match expectation {
            EvalExpectation::RunStatus { status } => trace.status == *status,
            EvalExpectation::ExactText { text } => transcript == *text,
            EvalExpectation::ContainsText { text } => transcript.contains(text),
            EvalExpectation::EventSequence { events: expected } => {
                contains_subsequence(&event_types, expected)
            }
            EvalExpectation::ToolCalled { tool_name } => trace
                .tool_calls
                .iter()
                .any(|tool| tool.tool_name.as_deref() == Some(tool_name)),
            EvalExpectation::ToolNotCalled { tool_name } => trace
                .tool_calls
                .iter()
                .all(|tool| tool.tool_name.as_deref() != Some(tool_name)),
            EvalExpectation::ErrorCode { code } => trace
                .errors
                .iter()
                .any(|error| error.code.as_deref() == Some(code)),
        };
        if !passed {
            errors.push(format!(
                "Expectation failed: {}",
                expectation_label(expectation)
            ));
        }
    }
    EvalCaseGradeResult {
        case_id,
        passed: errors.is_empty(),
        errors,
    }
}

pub fn hash_stable_value(value: &Value) -> String {
    let mut hasher = Sha256::new();
    hasher.update(stable_stringify(value));
    format!("sha256:{}", hex::encode(hasher.finalize()))
}

fn event_type(event: &CoreEvent) -> String {
    match event {
        CoreEvent::RunStarted { .. } => "RUN_STARTED",
        CoreEvent::TextStart { .. } => "TEXT_START",
        CoreEvent::TextDelta { .. } => "TEXT_DELTA",
        CoreEvent::TextEnd { .. } => "TEXT_END",
        CoreEvent::ReasoningDelta { .. } => "REASONING_DELTA",
        CoreEvent::ToolCallStart { .. } => "TOOL_CALL_START",
        CoreEvent::ToolCallArgs { .. } => "TOOL_CALL_ARGS",
        CoreEvent::ToolCallEnd { .. } => "TOOL_CALL_END",
        CoreEvent::ToolResult { .. } => "TOOL_RESULT",
        CoreEvent::ModelCallStart { .. } => "MODEL_CALL_START",
        CoreEvent::ModelCallEnd { .. } => "MODEL_CALL_END",
        CoreEvent::StateDelta { .. } => "STATE_DELTA",
        CoreEvent::RunFinished { .. } => "RUN_FINISHED",
        CoreEvent::RunError { .. } => "RUN_ERROR",
    }
    .into()
}

fn contains_subsequence(actual: &[String], expected: &[String]) -> bool {
    if expected.is_empty() {
        return true;
    }
    let mut index = 0;
    for item in actual {
        if item == &expected[index] {
            index += 1;
            if index == expected.len() {
                return true;
            }
        }
    }
    false
}

fn expectation_label(expectation: &EvalExpectation) -> String {
    serde_json::to_string(expectation).unwrap_or_else(|_| "unknown".into())
}
fn is_policy_denied(code: &str) -> bool {
    code == "tool_policy_denied"
        || code == "tool_policy_missing"
        || code.starts_with("tool_policy_deny")
}
fn contains_token(value: &str, token: &str) -> bool {
    value.to_lowercase().contains(&token.to_lowercase())
}
fn event_has_positive_retry(event: &CoreEvent) -> bool {
    event_trace_number(event, "retryAttempt").is_some_and(|value| value > 0.0)
}
fn event_has_recovered(event: &CoreEvent) -> bool {
    event_trace_bool(event, "recovered") || event_trace_bool(event, "retryRecovered")
}
fn event_has_timeout(event: &CoreEvent) -> bool {
    match event {
        CoreEvent::RunError { error, .. } => {
            contains_token(&error.code, "timeout") || contains_token(&error.message, "timed out")
        }
        CoreEvent::ToolResult {
            output,
            is_error: Some(true),
            ..
        } => json_contains(output, "timeout") || json_contains(output, "timed out"),
        _ => false,
    }
}
fn event_trace_number(event: &CoreEvent, key: &str) -> Option<f64> {
    event_trace(event)
        .and_then(|trace| trace.attributes.as_ref())
        .and_then(|attributes| attributes.get(key))
        .and_then(JsonValue::as_f64)
}
fn event_trace_bool(event: &CoreEvent, key: &str) -> bool {
    event_trace(event)
        .and_then(|trace| trace.attributes.as_ref())
        .and_then(|attributes| attributes.get(key))
        .and_then(JsonValue::as_bool)
        .unwrap_or(false)
}
fn event_trace(event: &CoreEvent) -> Option<&mido_protocol::TraceMetadata> {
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
        | CoreEvent::RunError { base, .. } => base.trace.as_ref(),
    }
}
fn json_contains(value: &JsonValue, token: &str) -> bool {
    match value {
        Value::String(value) => contains_token(value, token),
        Value::Array(values) => values.iter().any(|value| json_contains(value, token)),
        Value::Object(values) => values.values().any(|value| json_contains(value, token)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mido_protocol::{CoreEvent, CoreEventBase, RunFinishReason};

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
    fn calculates_and_grades_run_metrics() {
        let events = vec![
            CoreEvent::RunStarted {
                base: base(1),
                thread_id: None,
            },
            CoreEvent::TextDelta {
                base: base(2),
                text_id: "text-1".into(),
                delta: "Done".into(),
            },
            CoreEvent::RunFinished {
                base: base(3),
                finish_reason: RunFinishReason::Completed,
                pending_tool_call_id: None,
                pending_tool_call_ids: None,
            },
        ];
        let metrics = calculate_run_metrics(&events, &RunMetricOptions::default());
        assert_eq!(metrics.status, "completed");
        assert_eq!(metrics.efficiency.event_count, 3);
        assert!(
            !grade_case(
                "case-1",
                &events,
                &[EvalExpectation::ContainsText {
                    text: "missing".into()
                }]
            )
            .passed
        );
    }
}
