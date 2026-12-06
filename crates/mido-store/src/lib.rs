use async_trait::async_trait;
use mido_protocol::{now_iso, AgentMessage, CoreEvent, JsonObject, RunCheckpoint};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;
use tokio::fs;
use tokio::sync::Mutex;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct StorageScope {
    pub segments: Vec<String>,
}

pub const DEFAULT_STORAGE_SCOPE: StorageScope = StorageScope {
    segments: Vec::new(),
};

pub fn normalize_storage_scope(scope: Option<&StorageScope>) -> Result<StorageScope, StoreError> {
    let segments = scope
        .map(|scope| scope.segments.clone())
        .unwrap_or_else(|| vec!["default".into()]);
    if segments.is_empty() || segments.iter().any(|segment| segment.is_empty()) {
        return Err(StoreError::InvalidScope);
    }
    Ok(StorageScope { segments })
}

pub fn storage_scope_hash(scope: Option<&StorageScope>) -> Result<String, StoreError> {
    let scope = normalize_storage_scope(scope)?;
    let encoded = serde_json::to_vec(&scope.segments).expect("scope segments serialize");
    let mut hasher = Sha256::new();
    hasher.update(encoded);
    Ok(hex::encode(hasher.finalize())[..32].to_string())
}

pub fn storage_scope_id(scope: Option<&StorageScope>) -> Result<String, StoreError> {
    Ok(format!("scp_{}", storage_scope_hash(scope)?))
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThreadMessageIndexEntry {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_by_run_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub triggered_run_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ThreadSnapshot {
    pub thread_id: String,
    pub messages: Vec<AgentMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_index: Option<HashMap<String, ThreadMessageIndexEntry>>,
    pub state: JsonObject,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<JsonObject>,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct StoredThread {
    #[serde(flatten)]
    pub snapshot: ThreadSnapshot,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct EventStoreQuery {
    pub run_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_sequence: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("invalid storage scope")]
    InvalidScope,
    #[error("storage I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("storage serialization failed: {0}")]
    Serialization(#[from] serde_json::Error),
}

#[async_trait]
pub trait SessionStore: Send + Sync {
    async fn save_checkpoint(
        &self,
        scope: &StorageScope,
        checkpoint: &RunCheckpoint,
    ) -> Result<(), StoreError>;
    async fn load_checkpoint(
        &self,
        scope: &StorageScope,
        run_id: &str,
    ) -> Result<Option<RunCheckpoint>, StoreError>;
    async fn delete_checkpoint(&self, scope: &StorageScope, run_id: &str)
        -> Result<(), StoreError>;
    async fn heartbeat(&self, scope: &StorageScope, run_id: &str) -> Result<(), StoreError>;
}

#[async_trait]
pub trait ThreadStore: Send + Sync {
    async fn save_thread(
        &self,
        scope: &StorageScope,
        thread: &ThreadSnapshot,
    ) -> Result<(), StoreError>;
    async fn load_thread(
        &self,
        scope: &StorageScope,
        thread_id: &str,
    ) -> Result<Option<StoredThread>, StoreError>;
}

#[async_trait]
pub trait EventStore: Send + Sync {
    async fn append_event(&self, scope: &StorageScope, event: &CoreEvent)
        -> Result<(), StoreError>;
    async fn load_events(
        &self,
        scope: &StorageScope,
        query: &EventStoreQuery,
    ) -> Result<Vec<CoreEvent>, StoreError>;
}

#[derive(Clone, Debug)]
pub struct InMemorySessionStore {
    entries: Arc<Mutex<HashMap<(String, String), (RunCheckpoint, u64)>>>,
    ttl_ms: u64,
}

impl Default for InMemorySessionStore {
    fn default() -> Self {
        Self {
            entries: Arc::new(Mutex::new(HashMap::new())),
            ttl_ms: 300_000,
        }
    }
}

impl InMemorySessionStore {
    pub fn with_ttl_ms(mut self, ttl_ms: u64) -> Self {
        self.ttl_ms = ttl_ms;
        self
    }
}

#[async_trait]
impl SessionStore for InMemorySessionStore {
    async fn save_checkpoint(
        &self,
        scope: &StorageScope,
        checkpoint: &RunCheckpoint,
    ) -> Result<(), StoreError> {
        let key = (storage_scope_id(Some(scope))?, checkpoint.run_id.clone());
        self.entries
            .lock()
            .await
            .insert(key, (checkpoint.clone(), now_millis() + self.ttl_ms));
        Ok(())
    }

    async fn load_checkpoint(
        &self,
        scope: &StorageScope,
        run_id: &str,
    ) -> Result<Option<RunCheckpoint>, StoreError> {
        let key = (storage_scope_id(Some(scope))?, run_id.to_string());
        let mut entries = self.entries.lock().await;
        let Some((checkpoint, expires_at)) = entries.get(&key).cloned() else {
            return Ok(None);
        };
        if expires_at <= now_millis() {
            entries.remove(&key);
            return Ok(None);
        }
        Ok(Some(checkpoint))
    }

    async fn delete_checkpoint(
        &self,
        scope: &StorageScope,
        run_id: &str,
    ) -> Result<(), StoreError> {
        self.entries
            .lock()
            .await
            .remove(&(storage_scope_id(Some(scope))?, run_id.to_string()));
        Ok(())
    }

    async fn heartbeat(&self, scope: &StorageScope, run_id: &str) -> Result<(), StoreError> {
        let key = (storage_scope_id(Some(scope))?, run_id.to_string());
        if let Some((checkpoint, expires_at)) = self.entries.lock().await.get_mut(&key) {
            checkpoint.updated_at = now_iso();
            *expires_at = now_millis() + self.ttl_ms;
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct FileSystemSessionStore {
    root_dir: PathBuf,
    ttl_ms: u64,
}

impl FileSystemSessionStore {
    pub fn new(root_dir: impl Into<PathBuf>) -> Self {
        Self {
            root_dir: root_dir.into(),
            ttl_ms: 300_000,
        }
    }
    pub fn with_ttl_ms(mut self, ttl_ms: u64) -> Self {
        self.ttl_ms = ttl_ms;
        self
    }
    fn path(&self, scope: &StorageScope, run_id: &str) -> Result<PathBuf, StoreError> {
        Ok(self
            .root_dir
            .join("scopes")
            .join(storage_scope_id(Some(scope))?)
            .join("sessions")
            .join(format!("{run_id}.checkpoint.json")))
    }
}

#[derive(Serialize, Deserialize)]
struct StoredCheckpoint {
    checkpoint: RunCheckpoint,
    expires_at: u64,
}

#[async_trait]
impl SessionStore for FileSystemSessionStore {
    async fn save_checkpoint(
        &self,
        scope: &StorageScope,
        checkpoint: &RunCheckpoint,
    ) -> Result<(), StoreError> {
        let path = self.path(scope, &checkpoint.run_id)?;
        write_atomic(
            &path,
            &StoredCheckpoint {
                checkpoint: checkpoint.clone(),
                expires_at: now_millis() + self.ttl_ms,
            },
        )
        .await
    }
    async fn load_checkpoint(
        &self,
        scope: &StorageScope,
        run_id: &str,
    ) -> Result<Option<RunCheckpoint>, StoreError> {
        let path = self.path(scope, run_id)?;
        let content = match fs::read_to_string(path).await {
            Ok(content) => content,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let stored: StoredCheckpoint = serde_json::from_str(&content)?;
        if stored.expires_at <= now_millis() {
            let _ = fs::remove_file(self.path(scope, run_id)?).await;
            return Ok(None);
        }
        Ok(Some(stored.checkpoint))
    }
    async fn delete_checkpoint(
        &self,
        scope: &StorageScope,
        run_id: &str,
    ) -> Result<(), StoreError> {
        let _ = fs::remove_file(self.path(scope, run_id)?).await;
        Ok(())
    }
    async fn heartbeat(&self, scope: &StorageScope, run_id: &str) -> Result<(), StoreError> {
        let Some(checkpoint) = self.load_checkpoint(scope, run_id).await? else {
            return Ok(());
        };
        self.save_checkpoint(
            scope,
            &RunCheckpoint {
                updated_at: now_iso(),
                ..checkpoint
            },
        )
        .await
    }
}

#[derive(Clone, Debug)]
pub struct FileSystemThreadStore {
    root_dir: PathBuf,
}

impl FileSystemThreadStore {
    pub fn new(root_dir: impl Into<PathBuf>) -> Self {
        Self {
            root_dir: root_dir.into(),
        }
    }
    fn path(&self, scope: &StorageScope, thread_id: &str) -> Result<PathBuf, StoreError> {
        Ok(self
            .root_dir
            .join("scopes")
            .join(storage_scope_id(Some(scope))?)
            .join("threads")
            .join(thread_id)
            .join("snapshot.json"))
    }
}

#[async_trait]
impl ThreadStore for FileSystemThreadStore {
    async fn save_thread(
        &self,
        scope: &StorageScope,
        thread: &ThreadSnapshot,
    ) -> Result<(), StoreError> {
        let path = self.path(scope, &thread.thread_id)?;
        let stored = StoredThread {
            snapshot: thread.clone(),
            created_at: thread.updated_at.clone(),
        };
        write_atomic(&path, &stored).await
    }
    async fn load_thread(
        &self,
        scope: &StorageScope,
        thread_id: &str,
    ) -> Result<Option<StoredThread>, StoreError> {
        let content = match fs::read_to_string(self.path(scope, thread_id)?).await {
            Ok(content) => content,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        Ok(Some(serde_json::from_str(&content)?))
    }
}

#[derive(Clone, Debug)]
pub struct FileSystemEventStore {
    root_dir: PathBuf,
}

impl FileSystemEventStore {
    pub fn new(root_dir: impl Into<PathBuf>) -> Self {
        Self {
            root_dir: root_dir.into(),
        }
    }
    fn path(&self, scope: &StorageScope, event: &CoreEvent) -> Result<PathBuf, StoreError> {
        Ok(self
            .root_dir
            .join("scopes")
            .join(storage_scope_id(Some(scope))?)
            .join("runs")
            .join(event_base(event).run_id.clone())
            .join("events.jsonl"))
    }
    fn query_path(&self, scope: &StorageScope, run_id: &str) -> Result<PathBuf, StoreError> {
        Ok(self
            .root_dir
            .join("scopes")
            .join(storage_scope_id(Some(scope))?)
            .join("runs")
            .join(run_id)
            .join("events.jsonl"))
    }
}

#[async_trait]
impl EventStore for FileSystemEventStore {
    async fn append_event(
        &self,
        scope: &StorageScope,
        event: &CoreEvent,
    ) -> Result<(), StoreError> {
        let path = self.path(scope, event)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).await?;
        }
        let mut line = serde_json::to_string(event)?;
        line.push('\n');
        use tokio::io::AsyncWriteExt;
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .await?;
        file.write_all(line.as_bytes()).await?;
        Ok(())
    }
    async fn load_events(
        &self,
        scope: &StorageScope,
        query: &EventStoreQuery,
    ) -> Result<Vec<CoreEvent>, StoreError> {
        let path = self.query_path(scope, &query.run_id)?;
        let content = match fs::read_to_string(path).await {
            Ok(content) => content,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        };
        let mut events = content
            .lines()
            .filter_map(|line| serde_json::from_str::<CoreEvent>(line).ok())
            .filter(|event| event_sequence(event) > query.after_sequence.unwrap_or(0))
            .collect::<Vec<_>>();
        if let Some(limit) = query.limit {
            events.truncate(limit);
        }
        Ok(events)
    }
}

async fn write_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), StoreError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    let temp = path.with_extension("tmp");
    fs::write(&temp, format!("{}\n", serde_json::to_string_pretty(value)?)).await?;
    fs::rename(temp, path).await?;
    Ok(())
}

fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn event_sequence(event: &CoreEvent) -> i64 {
    event_base(event).sequence
}
fn event_base(event: &CoreEvent) -> &mido_protocol::CoreEventBase {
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
        | CoreEvent::RunError { base, .. } => base,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use mido_protocol::{
        CoreEvent, CoreEventBase, RunCheckpoint, RunFinishReason, ToolResultEnvelope,
    };
    use tempfile::tempdir;

    #[tokio::test]
    async fn persists_checkpoints_and_events_by_scope() {
        let dir = tempdir().expect("tempdir");
        let scope = StorageScope {
            segments: vec!["tenant".into(), "one".into()],
        };
        let session = FileSystemSessionStore::new(dir.path());
        let checkpoint = RunCheckpoint {
            run_id: "run-1".into(),
            thread_id: None,
            sequence: 1,
            run_started_at: None,
            source_message_ids: None,
            messages: Vec::new(),
            client_tools: None,
            context_budget: None,
            state: JsonObject::new(),
            metadata: None,
            pending_tool_calls: Vec::new(),
            submitted_tool_results: Vec::<ToolResultEnvelope>::new(),
            processed_tool_call_ids: Vec::new(),
            updated_at: now_iso(),
        };
        session
            .save_checkpoint(&scope, &checkpoint)
            .await
            .expect("save checkpoint");
        assert_eq!(
            session
                .load_checkpoint(&scope, "run-1")
                .await
                .expect("load checkpoint")
                .expect("checkpoint"),
            checkpoint
        );

        let events = FileSystemEventStore::new(dir.path());
        let event = CoreEvent::RunFinished {
            base: CoreEventBase {
                event_id: "event-1".into(),
                sequence: 2,
                run_id: "run-1".into(),
                message_id: "message-1".into(),
                timestamp: now_iso(),
                trace: None,
            },
            finish_reason: RunFinishReason::Completed,
            pending_tool_call_id: None,
            pending_tool_call_ids: None,
        };
        events
            .append_event(&scope, &event)
            .await
            .expect("append event");
        assert_eq!(
            events
                .load_events(
                    &scope,
                    &EventStoreQuery {
                        run_id: "run-1".into(),
                        after_sequence: None,
                        limit: None
                    }
                )
                .await
                .expect("load events"),
            vec![event]
        );
    }
}
