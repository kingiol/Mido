use crate::{RegisteredTool, ToolHandler};
use mido_mcp::{
    list_all_tools, ManagedMcpClient, McpError, McpPromptResult, McpResourceContents, McpToolClient,
};
use mido_protocol::{normalize_tool_definition, JsonObject, ToolDefinition, ToolExecutionPolicy};
use std::sync::Arc;

pub async fn create_mcp_server_tools(
    client: Arc<dyn McpToolClient>,
    name_prefix: &str,
) -> Result<Vec<RegisteredTool>, McpError> {
    let tools = list_all_tools(client.as_ref()).await?;
    Ok(tools
        .into_iter()
        .map(|tool| {
            let definition =
                mido_mcp::map_mcp_tool(&tool, ToolExecutionPolicy::Server, name_prefix);
            let remote_name = tool.name.clone();
            let client = Arc::clone(&client);
            let handler: ToolHandler = Arc::new(move |args: JsonObject, _context| {
                let client = Arc::clone(&client);
                let remote_name = remote_name.clone();
                Box::pin(async move {
                    client
                        .call_tool(&remote_name, Some(args))
                        .await
                        .map_err(|error| crate::ToolExecutionError::Failed(error.to_string()))
                })
            });
            RegisteredTool {
                definition,
                handler: Some(handler),
            }
        })
        .collect())
}

pub async fn read_mcp_resource(
    client: &dyn McpToolClient,
    uri: &str,
) -> Result<Vec<McpResourceContents>, McpError> {
    client.read_resource(uri).await
}

pub async fn get_mcp_prompt(
    client: &dyn McpToolClient,
    name: &str,
    arguments: Option<JsonObject>,
) -> Result<McpPromptResult, McpError> {
    client.get_prompt(name, arguments).await
}

#[derive(Clone, Debug)]
pub struct McpServerRefreshOutcome {
    pub added: Vec<ToolDefinition>,
    pub updated: Vec<ToolDefinition>,
    pub removed: Vec<String>,
}

pub async fn refresh_mcp_server_tools(
    runner: &crate::AgentRunner,
    client: &ManagedMcpClient,
    name_prefix: &str,
) -> Result<McpServerRefreshOutcome, McpError> {
    let refresh = client.refresh_tools().await?;
    let mut added = Vec::new();
    let mut updated = Vec::new();
    for tool in refresh.added.iter().chain(refresh.updated.iter()) {
        let registered = make_registered_tool(Arc::new(client.clone()), tool, name_prefix);
        let definition = runner.register_tool(registered).await;
        if refresh.added.iter().any(|item| item.name == tool.name) {
            added.push(definition);
        } else {
            updated.push(definition);
        }
    }
    let mut removed = Vec::new();
    for tool in refresh.removed {
        let definition = mido_mcp::map_mcp_tool(&tool, ToolExecutionPolicy::Server, name_prefix);
        let definition = normalize_tool_definition(definition);
        if runner
            .unregister_tool(definition.tool_id.as_deref().unwrap_or_default())
            .await
        {
            removed.push(definition.tool_id.unwrap_or_default());
        }
    }
    Ok(McpServerRefreshOutcome {
        added,
        updated,
        removed,
    })
}

fn make_registered_tool(
    client: Arc<dyn McpToolClient>,
    tool: &mido_mcp::McpTool,
    name_prefix: &str,
) -> RegisteredTool {
    let definition = mido_mcp::map_mcp_tool(tool, ToolExecutionPolicy::Server, name_prefix);
    let remote_name = tool.name.clone();
    let handler: ToolHandler = Arc::new(move |args: JsonObject, _context| {
        let client = Arc::clone(&client);
        let remote_name = remote_name.clone();
        Box::pin(async move {
            client
                .call_tool(&remote_name, Some(args))
                .await
                .map_err(|error| crate::ToolExecutionError::Failed(error.to_string()))
        })
    });
    RegisteredTool {
        definition,
        handler: Some(handler),
    }
}
