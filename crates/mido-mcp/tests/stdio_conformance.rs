use mido_mcp::{McpToolClient, StdioMcpClient};
use std::sync::Arc;

#[tokio::test]
async fn stdio_routes_concurrent_responses() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/mcp-stdio-fixture.mjs");
    let client = Arc::new(
        StdioMcpClient::new(
            "node",
            vec![fixture.to_string_lossy().into_owned()],
            "mido-rust-test",
            "0.1.0",
        )
        .await
        .expect("start stdio fixture"),
    );
    client.connect().await.expect("initialize fixture");
    let first = Arc::clone(&client);
    let second = Arc::clone(&client);
    let (first, second) = tokio::join!(
        first.call_tool(
            "lookup",
            Some(
                serde_json::json!({"query":"one"})
                    .as_object()
                    .expect("object")
                    .clone()
            )
        ),
        second.call_tool(
            "lookup",
            Some(
                serde_json::json!({"query":"two"})
                    .as_object()
                    .expect("object")
                    .clone()
            )
        ),
    );
    assert!(first.is_ok());
    assert!(second.is_ok());
    assert!(client.metrics().await.sent_requests >= 3);
    client.close().await;
}
