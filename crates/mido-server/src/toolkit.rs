use crate::RegisteredTool;
use mido_protocol::{JsonObject, ToolExecutionPolicy};
use mido_toolkit::InMemoryMemoryStore;
use serde_json::json;
use std::sync::Arc;
use tokio::sync::Mutex;

pub fn create_memory_tools(store: Arc<Mutex<InMemoryMemoryStore>>) -> Vec<RegisteredTool> {
    let list_store = Arc::clone(&store);
    let list = RegisteredTool {
        definition: mido_toolkit::create_tool(
            "memory_list_scopes",
            "List available long-term memory scopes.",
            json!({"type":"object", "additionalProperties":false}),
            ToolExecutionPolicy::Server,
            json!({"risk":"low", "effects":["read"], "scopes":["memory:read"]})
                .as_object()
                .cloned()
                .expect("object"),
            None,
            None,
        ),
        handler: Some(Arc::new(move |_args, _context| {
            let store = Arc::clone(&list_store);
            Box::pin(async move { Ok(json!({"scopes": store.lock().await.list_scopes()})) }) as _
        })),
    };
    let search_store = Arc::clone(&store);
    let search = RegisteredTool {
        definition: mido_toolkit::create_tool(
            "memory_search",
            "Search long-term memory entries inside a scope.",
            json!({"type":"object", "required":["scope","query"]}),
            ToolExecutionPolicy::Server,
            json!({"risk":"low", "effects":["read"], "scopes":["memory:read"]})
                .as_object()
                .cloned()
                .expect("object"),
            None,
            None,
        ),
        handler: Some(Arc::new(move |args: JsonObject, _context| {
            let store = Arc::clone(&search_store);
            Box::pin(async move {
                let scope = args
                    .get("scope")
                    .and_then(|value| value.as_str())
                    .ok_or_else(|| crate::ToolExecutionError::Failed("scope is required".into()))?;
                let query = args
                    .get("query")
                    .and_then(|value| value.as_str())
                    .ok_or_else(|| crate::ToolExecutionError::Failed("query is required".into()))?;
                let limit = args
                    .get("limit")
                    .and_then(|value| value.as_u64())
                    .unwrap_or(10) as usize;
                Ok(
                    json!({"scope": scope, "entries": store.lock().await.search(scope, query, limit)}),
                )
            }) as _
        })),
    };
    let write_store = Arc::clone(&store);
    let write = RegisteredTool {
        definition: mido_toolkit::create_tool(
            "memory_write",
            "Write a long-term memory entry inside a scope.",
            json!({"type":"object", "required":["scope","text","reason"]}),
            ToolExecutionPolicy::ClientInteractive,
            json!({"risk":"high", "effects":["write"], "scopes":["memory:write"]})
                .as_object()
                .cloned()
                .expect("object"),
            None,
            None,
        ),
        handler: Some(Arc::new(move |args: JsonObject, _context| {
            let store = Arc::clone(&write_store);
            Box::pin(async move {
                let scope = args
                    .get("scope")
                    .and_then(|value| value.as_str())
                    .ok_or_else(|| crate::ToolExecutionError::Failed("scope is required".into()))?;
                let text = args
                    .get("text")
                    .and_then(|value| value.as_str())
                    .ok_or_else(|| crate::ToolExecutionError::Failed("text is required".into()))?;
                let reason = args
                    .get("reason")
                    .and_then(|value| value.as_str())
                    .map(str::to_owned);
                Ok(serde_json::to_value(
                    store.lock().await.write(
                        scope,
                        text,
                        reason,
                        None,
                        args.get("confidence").and_then(|value| value.as_f64()),
                        args.get("metadata")
                            .and_then(|value| value.as_object())
                            .cloned(),
                    ),
                )
                .unwrap_or_default())
            }) as _
        })),
    };
    vec![list, search, write]
}
