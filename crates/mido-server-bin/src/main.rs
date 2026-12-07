use axum::Router;
use mido_http::router;
use mido_mcp::{ManagedMcpClient, StdioMcpClient, StreamableHttpClient};
use mido_protocol::{JsonObject, ToolExecutionPolicy};
use mido_server::{
    adapters::{OpenAiCompatibleAdapter, OpenAiCompatibleOptions},
    toolkit::create_memory_tools,
    AgentRunner, RegisteredTool, ToolHandler,
};
use mido_skills::load_skills_from_directory;
use mido_store::{FileSystemEventStore, FileSystemSessionStore, FileSystemThreadStore};
use mido_toolkit::InMemoryMemoryStore;
use serde_json::json;
use std::{env, sync::Arc};
use tokio::sync::Mutex;

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv();
    let api_key = env::var("DEEPSEEK_API_KEY")
        .or_else(|_| env::var("OPENAI_API_KEY"))
        .expect("DEEPSEEK_API_KEY or OPENAI_API_KEY is required");
    let model = env::var("DEEPSEEK_MODEL")
        .or_else(|_| env::var("OPENAI_MODEL"))
        .unwrap_or_else(|_| "deepseek-chat".into());
    let base_url = env::var("DEEPSEEK_BASE_URL")
        .or_else(|_| env::var("OPENAI_BASE_URL"))
        .unwrap_or_else(|_| "https://api.deepseek.com".into());
    let port = env::var("PORT")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(3030);
    let mut options = OpenAiCompatibleOptions::new(api_key, model);
    options.base_url = base_url;
    let mut runner = AgentRunner::new(Arc::new(OpenAiCompatibleAdapter::new(options)));
    if let Ok(root_dir) = env::var("MIDO_STORE_DIR") {
        runner = runner
            .with_session_store(FileSystemSessionStore::new(&root_dir))
            .with_thread_store(FileSystemThreadStore::new(&root_dir))
            .with_event_store(FileSystemEventStore::new(&root_dir));
    }
    if let Ok(skill_root) = env::var("MIDO_SKILL_ROOT") {
        if let Ok(summaries) = load_skills_from_directory(&skill_root).await {
            let mut packages = Vec::new();
            for summary in summaries.into_iter().take(3) {
                if let Ok(package) = mido_skills::load_skill(summary).await {
                    packages.push(package);
                }
            }
            runner = runner.with_skill_packages(packages);
        }
    }
    let memory_store = Arc::new(Mutex::new(InMemoryMemoryStore::default()));
    for tool in create_memory_tools(Arc::clone(&memory_store)) {
        runner.register_tool(tool).await;
    }
    runner.register_tool(weather_tool()).await;
    if let Ok(mcp_url) = env::var("MIDO_SERVER_MCP_URL") {
        let client = ManagedMcpClient::new(StreamableHttpClient::new(
            mcp_url.clone(),
            "mido-server-bin",
            env!("CARGO_PKG_VERSION"),
        ));
        if let Err(error) = client.connect().await {
            eprintln!("MIDO_SERVER_MCP_URL connection failed: {error}");
        } else if let Ok(tools) =
            mido_server::mcp::create_mcp_server_tools(std::sync::Arc::new(client), "mcp_").await
        {
            for tool in tools {
                runner.register_tool(tool).await;
            }
        }
    }
    if let Ok(command) = env::var("MIDO_SERVER_MCP_COMMAND") {
        let args = env::var("MIDO_SERVER_MCP_ARGS")
            .ok()
            .map(|value| parse_mcp_args(&value))
            .unwrap_or_default();
        let cwd = env::var("MIDO_SERVER_MCP_CWD").ok();
        match validate_stdio_mcp_config(&command, &args, cwd.as_deref()) {
            Ok(()) => {}
            Err(error) => {
                eprintln!("MIDO_SERVER_MCP_COMMAND rejected: {error}");
                return;
            }
        }
        match StdioMcpClient::with_options(
            command,
            args,
            "mido-server-bin",
            env!("CARGO_PKG_VERSION"),
            None,
            cwd,
            None,
            None,
        )
        .await
        {
            Ok(client) => {
                if let Err(error) = client.connect().await {
                    eprintln!("MIDO_SERVER_MCP_COMMAND connection failed: {error}");
                } else if let Ok(tools) =
                    mido_server::mcp::create_mcp_server_tools(Arc::new(client), "mcp_").await
                {
                    for tool in tools {
                        runner.register_tool(tool).await;
                    }
                }
            }
            Err(error) => eprintln!("MIDO_SERVER_MCP_COMMAND start failed: {error}"),
        }
    }
    let runner = Arc::new(runner);
    let app: Router = router(runner);
    let bind_host = env::var("MIDO_BIND_HOST").unwrap_or_else(|_| "0.0.0.0".into());
    let listener = tokio::net::TcpListener::bind((bind_host.as_str(), port))
        .await
        .expect("bind server port");
    println!("Mido Rust server listening on http://{bind_host}:{port}");
    axum::serve(listener, app)
        .await
        .expect("serve HTTP application");
}

fn parse_mcp_args(value: &str) -> Vec<String> {
    serde_json::from_str(value)
        .unwrap_or_else(|_| value.split_whitespace().map(str::to_owned).collect())
}

fn validate_stdio_mcp_config(
    command: &str,
    args: &[String],
    cwd: Option<&str>,
) -> Result<(), String> {
    if command.trim().is_empty() {
        return Err("command must not be empty".into());
    }
    if args.len() > 64 {
        return Err("at most 64 command arguments are allowed".into());
    }
    if let Some(cwd) = cwd {
        if !std::path::Path::new(cwd).is_dir() {
            return Err(format!("cwd is not a directory: {cwd}"));
        }
    }
    if let Ok(allowed) = env::var("MIDO_SERVER_MCP_ALLOWED_COMMANDS") {
        let allowed = allowed
            .split(',')
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .collect::<Vec<_>>();
        if !allowed.is_empty() && !allowed.iter().any(|item| *item == command) {
            return Err(format!(
                "command is not in MIDO_SERVER_MCP_ALLOWED_COMMANDS: {command}"
            ));
        }
    }
    Ok(())
}

fn weather_tool() -> RegisteredTool {
    let handler: ToolHandler = Arc::new(|args: JsonObject, _context| {
        Box::pin(async move {
            let city = args
                .get("city")
                .and_then(|value| value.as_str())
                .unwrap_or("unknown")
                .trim()
                .to_lowercase();
            let (summary, temperature) = match city.as_str() {
                "shanghai" => ("humid and bright", 24.0),
                "hangzhou" => ("cloudy with light rain", 21.0),
                "beijing" => ("dry and windy", 18.0),
                "tokyo" => ("clear with a cool breeze", 19.0),
                "singapore" => ("warm with scattered showers", 30.0),
                _ => ("clear", 21.0),
            };
            Ok(json!({"city": city, "summary": summary, "temperatureC": temperature}))
        })
    });
    RegisteredTool {
        definition: mido_protocol::ToolDefinition {
            tool_id: None,
            name: "getWeather".into(),
            model_name: None,
            description: "Look up a city weather report inside the server runtime.".into(),
            input_schema: json!({"type":"object", "required":["city"]}),
            result_schema: json!({"type":"object"}),
            execution_policy: ToolExecutionPolicy::Server,
            timeout_ms: None,
            metadata: Some(
                json!({"policy":{"risk":"low","effects":["read"],"scopes":["weather:read"]}})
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
    use super::validate_stdio_mcp_config;

    #[test]
    fn rejects_empty_stdio_command_and_excessive_arguments() {
        assert!(validate_stdio_mcp_config("", &[], None).is_err());
        let args = (0..65).map(|index| index.to_string()).collect::<Vec<_>>();
        assert!(validate_stdio_mcp_config("node", &args, None).is_err());
    }
}
