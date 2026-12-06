use crate::{AgentRunner, RegisteredTool, ToolHandler};
use mido_protocol::{create_id, AgentMessage, MessagePart, ToolExecutionPolicy};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub fn create_agent_tool(
    name: impl Into<String>,
    description: impl Into<String>,
    runner: Arc<AgentRunner>,
) -> RegisteredTool {
    let name = name.into();
    let handler: ToolHandler = Arc::new(move |args, _context| {
        let runner = Arc::clone(&runner);
        Box::pin(async move {
            let task = args
                .get("task")
                .and_then(|value| value.as_str())
                .ok_or_else(|| crate::ToolExecutionError::Failed("task is required".into()))?;
            let request = mido_protocol::RunStartRequest {
                run_id: Some(create_id("child-run")),
                thread_id: None,
                messages: vec![AgentMessage {
                    id: create_id("message"),
                    role: "user".into(),
                    content: vec![MessagePart::Text { text: task.into() }],
                    created_at: mido_protocol::now_iso(),
                }],
                client_tools: None,
                context_budget: None,
                state: None,
                metadata: None,
            };
            let events = runner.run(request).await;
            let trace = mido_protocol::build_run_trace(&events);
            let output = events
                .iter()
                .filter_map(|event| match event {
                    mido_protocol::CoreEvent::TextDelta { delta, .. } => Some(delta.as_str()),
                    _ => None,
                })
                .collect::<String>();
            Ok(
                json!({"status": trace.status, "output": output, "eventCount": trace.event_count, "modelCallCount": trace.model_calls.len(), "toolCallCount": trace.tool_calls.len()}),
            )
        })
    });
    RegisteredTool {
        definition: mido_protocol::ToolDefinition {
            tool_id: None,
            name,
            model_name: None,
            description: description.into(),
            input_schema: json!({"type":"object", "required":["task"]}),
            result_schema: json!({"type":"object"}),
            execution_policy: ToolExecutionPolicy::Server,
            timeout_ms: None,
            metadata: Some(
                json!({"agent":{"kind":"child"}})
                    .as_object()
                    .cloned()
                    .expect("object"),
            ),
        },
        handler: Some(handler),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowAgentRequest {
    pub id: String,
    pub task: String,
    #[serde(default)]
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub runner_id: Option<String>,
}

pub fn create_agent_workflow_tool(
    name: impl Into<String>,
    description: impl Into<String>,
    runners: HashMap<String, Arc<AgentRunner>>,
    max_agents: usize,
) -> RegisteredTool {
    create_agent_workflow_tool_with_limits(name, description, runners, max_agents, 1)
}

pub fn create_agent_workflow_tool_with_limits(
    name: impl Into<String>,
    description: impl Into<String>,
    runners: HashMap<String, Arc<AgentRunner>>,
    max_agents: usize,
    max_parallel_agents: usize,
) -> RegisteredTool {
    let name = name.into();
    let max_parallel_agents = max_parallel_agents.max(1);
    let handler: ToolHandler = Arc::new(move |args, _context| {
        let runners = runners.clone();
        Box::pin(async move {
            let agents: Vec<WorkflowAgentRequest> = serde_json::from_value(
                args.get("agents").cloned().unwrap_or_default(),
            )
            .map_err(|error| {
                crate::ToolExecutionError::Failed(format!("invalid workflow agents: {error}"))
            })?;
            if agents.is_empty() {
                return Err(crate::ToolExecutionError::Failed(
                    "agents must not be empty".into(),
                ));
            }
            if agents.len() > max_agents {
                return Err(crate::ToolExecutionError::Failed(format!(
                    "workflow exceeds max_agents={max_agents}"
                )));
            }
            let declared = agents
                .iter()
                .map(|agent| agent.id.as_str())
                .collect::<HashSet<_>>();
            if declared.len() != agents.len() {
                return Err(crate::ToolExecutionError::Failed(
                    "workflow agent ids must be unique".into(),
                ));
            }
            for agent in &agents {
                if agent
                    .depends_on
                    .iter()
                    .any(|dependency| !declared.contains(dependency.as_str()))
                {
                    return Err(crate::ToolExecutionError::Failed(format!(
                        "agent {} depends on unknown agent",
                        agent.id
                    )));
                }
            }
            let mut completed = HashMap::new();
            while completed.len() < agents.len() {
                let ready = agents
                    .iter()
                    .filter(|agent| {
                        !completed.contains_key(&agent.id)
                            && agent
                                .depends_on
                                .iter()
                                .all(|dependency| completed.contains_key(dependency))
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                if ready.is_empty() {
                    return Err(crate::ToolExecutionError::Failed(
                        "workflow contains a dependency cycle".into(),
                    ));
                }
                for batch in ready.chunks(max_parallel_agents) {
                    let tasks = batch.iter().map(|agent| {
                        let runner_id = agent.runner_id.clone().unwrap_or_else(|| agent.id.clone());
                        let runner = runners.get(&runner_id).cloned();
                        let dependency_context = agent
                            .depends_on
                            .iter()
                            .filter_map(|dependency| {
                                completed.get(dependency).map(|value| {
                                    format!("\nDependency {dependency} output:\n{value}")
                                })
                            })
                            .collect::<String>();
                        let agent = agent.clone();
                        async move {
                            let runner = runner.ok_or_else(|| {
                                crate::ToolExecutionError::Failed(format!(
                                    "no runner registered for {}",
                                    agent.id
                                ))
                            })?;
                            let request = mido_protocol::RunStartRequest {
                                run_id: Some(create_id("workflow-run")),
                                thread_id: None,
                                messages: vec![AgentMessage {
                                    id: create_id("message"),
                                    role: "user".into(),
                                    content: vec![MessagePart::Text {
                                        text: format!("{}{}", agent.task, dependency_context),
                                    }],
                                    created_at: mido_protocol::now_iso(),
                                }],
                                client_tools: None,
                                context_budget: None,
                                state: None,
                                metadata: None,
                            };
                            let events = runner.run(request).await;
                            let output = events
                                .iter()
                                .filter_map(|event| match event {
                                    mido_protocol::CoreEvent::TextDelta { delta, .. } => {
                                        Some(delta.as_str())
                                    }
                                    _ => None,
                                })
                                .collect::<String>();
                            Ok::<(String, String), crate::ToolExecutionError>((agent.id, output))
                        }
                    });
                    for result in futures_util::future::join_all(tasks).await {
                        let (id, output) = result?;
                        completed.insert(id, output);
                    }
                }
            }
            Ok(json!({"agents": completed}))
        })
    });
    RegisteredTool {
        definition: mido_protocol::ToolDefinition {
            tool_id: None,
            name,
            model_name: None,
            description: description.into(),
            input_schema: json!({"type":"object", "required":["agents"]}),
            result_schema: json!({"type":"object"}),
            execution_policy: ToolExecutionPolicy::Server,
            timeout_ms: None,
            metadata: Some(
                json!({"agent":{"kind":"workflow"}})
                    .as_object()
                    .cloned()
                    .expect("object"),
            ),
        },
        handler: Some(handler),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ToolExecutionContext;
    use mido_protocol::JsonObject;

    #[tokio::test]
    async fn rejects_workflow_dependency_cycles() {
        let tool = create_agent_workflow_tool("workflow", "workflow", HashMap::new(), 4);
        let handler = tool.handler.expect("workflow handler");
        let error = handler(
            json!({"agents":[{"id":"a","task":"a","dependsOn":["b"]},{"id":"b","task":"b","dependsOn":["a"]}]}).as_object().cloned().expect("args"),
            ToolExecutionContext { run_id: "run-1".into(), thread_id: None, state: JsonObject::new(), messages: Vec::new(), tool_call: None },
        ).await.expect_err("cycle should fail");
        assert!(
            error.to_string().contains("dependency cycle")
                || error.to_string().contains("no runner")
        );
    }
}
