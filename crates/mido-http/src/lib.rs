use axum::{
    extract::State,
    http::StatusCode,
    response::sse::{Event, KeepAlive, Sse},
    routing::{get, post, Router},
    Json,
};
use futures_util::{Stream, StreamExt};
use mido_protocol::{CoreEvent, RunCancelRequest, RunResumeRequest, RunStartRequest};
use mido_server::AgentRunner;
use std::{convert::Infallible, sync::Arc};

#[derive(Clone)]
pub struct AppState {
    pub runner: Arc<AgentRunner>,
}

pub fn router(runner: Arc<AgentRunner>) -> Router {
    Router::new()
        .route("/run", post(start_run))
        .route("/resume", post(resume_run))
        .route("/cancel", post(cancel_run))
        .route("/api/run", post(start_run))
        .route("/api/resume", post(resume_run))
        .route("/api/cancel", post(cancel_run))
        .route("/api/health", get(health))
        .route("/api/skills", get(skills))
        .with_state(AppState { runner })
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({"status":"ok","runtime":"rust"}))
}
async fn skills() -> Json<serde_json::Value> {
    Json(serde_json::json!({"skills": []}))
}

async fn start_run(
    State(state): State<AppState>,
    Json(request): Json<RunStartRequest>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    event_stream(state.runner.run_stream(request))
}

async fn resume_run(
    State(state): State<AppState>,
    Json(request): Json<RunResumeRequest>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    event_stream(state.runner.resume_stream(request))
}

async fn cancel_run(
    State(state): State<AppState>,
    Json(request): Json<RunCancelRequest>,
) -> Result<Json<Option<CoreEvent>>, StatusCode> {
    Ok(Json(state.runner.cancel_run(request).await))
}

fn event_stream<S>(events: S) -> Sse<impl Stream<Item = Result<Event, Infallible>>>
where
    S: Stream<Item = CoreEvent> + Send + 'static,
{
    let stream = events.map(|event| {
        let encoded = Event::default()
            .json_data(event)
            .expect("CoreEvent must be JSON serializable");
        Ok::<Event, Infallible>(encoded)
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use http_body_util::BodyExt;
    use mido_protocol::{AgentMessage, MessagePart, ModelProviderMetadata, RunStartRequest};
    use mido_server::{
        ModelAdapter, ModelAdapterError, ModelAdapterInput, ModelEvent, ModelEventStream,
    };
    use std::sync::Arc;
    use tower::ServiceExt;

    struct Adapter;

    #[async_trait]
    impl ModelAdapter for Adapter {
        async fn run(
            &self,
            _input: ModelAdapterInput,
        ) -> Result<ModelEventStream, ModelAdapterError> {
            Ok(Box::pin(futures_util::stream::iter(vec![
                Ok(ModelEvent::TextDelta {
                    text_id: Some("text-1".into()),
                    delta: "ok".into(),
                }),
                Ok(ModelEvent::Done {
                    finish_reason: Some("stop".into()),
                    provider_metadata: Some(ModelProviderMetadata {
                        provider: Some("fixture".into()),
                        model: Some("fixture".into()),
                        request_id: None,
                        usage: None,
                        raw_finish_reason: None,
                    }),
                }),
            ])))
        }
    }

    #[tokio::test]
    async fn serves_run_events_as_sse() {
        let runner = Arc::new(AgentRunner::new(Arc::new(Adapter)));
        let app = router(runner);
        let request = RunStartRequest {
            run_id: Some("run-http".into()),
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
        };
        let response = app
            .oneshot(
                axum::http::Request::post("/run")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::to_vec(&request).expect("request"),
                    ))
                    .expect("body"),
            )
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::OK);
        let body = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        let text = String::from_utf8(body.to_vec()).expect("utf8");
        assert!(text.contains("RUN_STARTED"));
        assert!(text.contains("RUN_FINISHED"));
    }
}
