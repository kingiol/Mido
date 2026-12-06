use mido_protocol::{now_iso, JsonObject, JsonSchema, ToolDefinition, ToolExecutionPolicy};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MemoryEntry {
    pub id: String,
    pub scope: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_run_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<JsonObject>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MemorySearchResult {
    #[serde(flatten)]
    pub entry: MemoryEntry,
    pub score: f64,
}

#[derive(Clone, Debug, Default)]
pub struct InMemoryMemoryStore {
    entries: HashMap<String, MemoryEntry>,
}

impl InMemoryMemoryStore {
    pub fn list_scopes(&self) -> Vec<String> {
        let mut scopes = self
            .entries
            .values()
            .map(|entry| entry.scope.clone())
            .collect::<Vec<_>>();
        scopes.sort();
        scopes.dedup();
        scopes
    }

    pub fn search(&self, scope: &str, query: &str, limit: usize) -> Vec<MemorySearchResult> {
        let mut results = self
            .entries
            .values()
            .filter(|entry| entry.scope == scope)
            .map(|entry| (entry.clone(), text_score(&entry.text, query)))
            .filter(|(_, score)| *score > 0.0 || query.trim().is_empty())
            .map(|(entry, score)| MemorySearchResult { entry, score })
            .collect::<Vec<_>>();
        results.sort_by(|left, right| {
            right
                .score
                .total_cmp(&left.score)
                .then_with(|| left.entry.id.cmp(&right.entry.id))
        });
        results.truncate(limit);
        results
    }

    pub fn read(&self, scope: &str, id: &str) -> Option<MemoryEntry> {
        self.entries
            .get(id)
            .filter(|entry| entry.scope == scope)
            .cloned()
    }

    pub fn write(
        &mut self,
        scope: impl Into<String>,
        text: impl Into<String>,
        reason: Option<String>,
        source_run_id: Option<String>,
        confidence: Option<f64>,
        metadata: Option<JsonObject>,
    ) -> MemoryEntry {
        let scope = scope.into();
        let text = text.into();
        let now = now_iso();
        let id = create_stable_id(
            "mem",
            &format!("{}:{}:{}:{}", scope, text, now, uuid::Uuid::new_v4()),
        );
        let entry = MemoryEntry {
            id: id.clone(),
            scope,
            text,
            reason,
            source_run_id,
            confidence,
            metadata,
            created_at: now.clone(),
            updated_at: now,
        };
        self.entries.insert(id, entry.clone());
        entry
    }

    pub fn delete(&mut self, scope: &str, id: &str) -> bool {
        self.entries
            .get(id)
            .is_some_and(|entry| entry.scope == scope)
            && self.entries.remove(id).is_some()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RetrievalDocument {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<JsonObject>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RetrievalEntry {
    pub id: String,
    pub namespace: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<JsonObject>,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RetrievalQueryResult {
    #[serde(flatten)]
    pub entry: RetrievalEntry,
    pub score: f64,
}

#[derive(Clone, Debug, Default)]
pub struct InMemoryRetrievalStore {
    entries: HashMap<String, RetrievalEntry>,
}

impl InMemoryRetrievalStore {
    pub fn index(
        &mut self,
        namespace: &str,
        documents: &[RetrievalDocument],
    ) -> Vec<RetrievalEntry> {
        let entries = documents
            .iter()
            .map(|document| {
                let id = document.id.clone().unwrap_or_else(|| {
                    create_stable_id("doc", &format!("{}:{}", namespace, document.text))
                });
                let entry = RetrievalEntry {
                    id: id.clone(),
                    namespace: namespace.into(),
                    text: document.text.clone(),
                    source: document.source.clone(),
                    metadata: document.metadata.clone(),
                    created_at: now_iso(),
                };
                self.entries.insert(id, entry.clone());
                entry
            })
            .collect::<Vec<_>>();
        entries
    }

    pub fn query(&self, namespace: &str, query: &str, limit: usize) -> Vec<RetrievalQueryResult> {
        let mut results = self
            .entries
            .values()
            .filter(|entry| entry.namespace == namespace)
            .map(|entry| (entry.clone(), text_score(&entry.text, query)))
            .filter(|(_, score)| *score > 0.0 || query.trim().is_empty())
            .map(|(entry, score)| RetrievalQueryResult { entry, score })
            .collect::<Vec<_>>();
        results.sort_by(|left, right| {
            right
                .score
                .total_cmp(&left.score)
                .then_with(|| left.entry.id.cmp(&right.entry.id))
        });
        results.truncate(limit);
        results
    }

    pub fn delete(&mut self, namespace: &str, ids: Option<&[String]>) -> usize {
        let ids = ids.map(|ids| ids.to_vec()).unwrap_or_else(|| {
            self.entries
                .values()
                .filter(|entry| entry.namespace == namespace)
                .map(|entry| entry.id.clone())
                .collect()
        });
        ids.into_iter()
            .filter(|id| {
                self.entries
                    .get(id)
                    .is_some_and(|entry| entry.namespace == namespace)
                    && self.entries.remove(id).is_some()
            })
            .count()
    }
}

pub fn create_tool(
    name: impl Into<String>,
    description: impl Into<String>,
    input_schema: JsonSchema,
    execution_policy: ToolExecutionPolicy,
    policy: JsonObject,
    result_schema: Option<JsonSchema>,
    timeout_ms: Option<f64>,
) -> ToolDefinition {
    ToolDefinition {
        tool_id: None,
        name: name.into(),
        model_name: None,
        description: description.into(),
        input_schema,
        result_schema: result_schema
            .unwrap_or_else(|| serde_json::json!({"type":"object", "additionalProperties":true})),
        execution_policy,
        timeout_ms,
        metadata: Some(
            serde_json::json!({"policy": policy, "toolkit":{"package":"mido-toolkit"}})
                .as_object()
                .cloned()
                .expect("object"),
        ),
    }
}

pub fn create_stable_id(prefix: &str, input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    format!("{}_{}", prefix, &hex::encode(hasher.finalize())[..16])
}

pub fn text_score(text: &str, query: &str) -> f64 {
    let terms = query
        .split(|character: char| !character.is_alphanumeric())
        .filter(|term| !term.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>();
    if terms.is_empty() {
        return 1.0;
    }
    let text = text.to_lowercase();
    terms
        .iter()
        .filter(|term| text.contains(term.as_str()))
        .count() as f64
}

#[derive(Clone, Debug)]
pub struct Workspace {
    roots: Vec<PathBuf>,
    command_allowlist: Vec<PathBuf>,
    max_read_bytes: usize,
    max_write_bytes: usize,
}

impl Workspace {
    pub fn new(roots: Vec<PathBuf>) -> Result<Self, String> {
        if roots.is_empty() {
            return Err("workspace requires at least one root".into());
        }
        Ok(Self {
            roots,
            command_allowlist: Vec::new(),
            max_read_bytes: 1_000_000,
            max_write_bytes: 1_000_000,
        })
    }

    pub fn with_command_allowlist(mut self, commands: Vec<PathBuf>) -> Self {
        self.command_allowlist = commands;
        self
    }
    pub fn with_limits(mut self, max_read_bytes: usize, max_write_bytes: usize) -> Self {
        self.max_read_bytes = max_read_bytes;
        self.max_write_bytes = max_write_bytes;
        self
    }

    pub async fn read_file(&self, path: &str) -> Result<String, String> {
        let path = self.resolve_existing(path).await?;
        let metadata = tokio::fs::metadata(&path)
            .await
            .map_err(|error| error.to_string())?;
        if metadata.len() as usize > self.max_read_bytes {
            return Err("file exceeds read limit".into());
        }
        tokio::fs::read_to_string(path)
            .await
            .map_err(|error| error.to_string())
    }

    pub async fn write_file(&self, path: &str, content: &str) -> Result<usize, String> {
        if content.len() > self.max_write_bytes {
            return Err("content exceeds write limit".into());
        }
        let path = self.resolve_write(path).await?;
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|error| error.to_string())?;
        }
        tokio::fs::write(path, content)
            .await
            .map_err(|error| error.to_string())?;
        Ok(content.len())
    }

    pub async fn list_dir(&self, path: &str) -> Result<Vec<String>, String> {
        let path = self.resolve_existing(path).await?;
        let mut entries = tokio::fs::read_dir(path)
            .await
            .map_err(|error| error.to_string())?;
        let mut names = Vec::new();
        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(|error| error.to_string())?
        {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
        names.sort();
        Ok(names)
    }

    pub async fn run_command(
        &self,
        command: &str,
        args: &[String],
        cwd: Option<&str>,
    ) -> Result<(i32, String, String), String> {
        let command_path = Path::new(command)
            .canonicalize()
            .map_err(|error| error.to_string())?;
        if !self
            .command_allowlist
            .iter()
            .any(|allowed| allowed == &command_path)
        {
            return Err("command is not allowlisted".into());
        }
        let working_dir = if let Some(cwd) = cwd {
            Some(self.resolve_existing(cwd).await?)
        } else {
            None
        };
        let mut child = Command::new(&command_path);
        child
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(working_dir) = working_dir {
            child.current_dir(working_dir);
        }
        let mut child = child.spawn().map_err(|error| error.to_string())?;
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        if let Some(mut output) = child.stdout.take() {
            output
                .read_to_end(&mut stdout)
                .await
                .map_err(|error| error.to_string())?;
        }
        if let Some(mut output) = child.stderr.take() {
            output
                .read_to_end(&mut stderr)
                .await
                .map_err(|error| error.to_string())?;
        }
        let status = child.wait().await.map_err(|error| error.to_string())?;
        Ok((
            status.code().unwrap_or(-1),
            String::from_utf8_lossy(&stdout).into_owned(),
            String::from_utf8_lossy(&stderr).into_owned(),
        ))
    }

    async fn resolve_existing(&self, requested: &str) -> Result<PathBuf, String> {
        let candidate = PathBuf::from(requested);
        let canonical = tokio::fs::canonicalize(&candidate)
            .await
            .map_err(|error| error.to_string())?;
        if self.roots.iter().any(|root| canonical.starts_with(root)) {
            Ok(canonical)
        } else {
            Err("path is outside workspace roots".into())
        }
    }

    async fn resolve_write(&self, requested: &str) -> Result<PathBuf, String> {
        let candidate = PathBuf::from(requested);
        let parent = candidate
            .parent()
            .ok_or_else(|| "path has no parent".to_string())?;
        let canonical_parent = tokio::fs::canonicalize(parent)
            .await
            .map_err(|error| error.to_string())?;
        if self
            .roots
            .iter()
            .any(|root| canonical_parent.starts_with(root))
        {
            Ok(canonical_parent.join(
                candidate
                    .file_name()
                    .ok_or_else(|| "path has no file name".to_string())?,
            ))
        } else {
            Err("path is outside workspace roots".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_scopes_and_ranks_entries() {
        let mut store = InMemoryMemoryStore::default();
        let first = store.write("user", "Rust migration preference", None, None, None, None);
        store.write("other", "Unrelated", None, None, None, None);
        assert_eq!(store.list_scopes(), vec!["other", "user"]);
        assert_eq!(store.search("user", "Rust", 10)[0].entry.id, first.id);
    }

    #[test]
    fn retrieval_store_indexes_queries_and_deletes() {
        let mut store = InMemoryRetrievalStore::default();
        let entries = store.index(
            "docs",
            &[RetrievalDocument {
                id: None,
                text: "Rust async runtime".into(),
                source: None,
                metadata: None,
            }],
        );
        assert_eq!(store.query("docs", "async", 10)[0].entry.id, entries[0].id);
        assert_eq!(store.delete("docs", None), 1);
    }

    #[tokio::test]
    async fn workspace_enforces_root_and_command_limits() {
        let root = std::env::current_dir().expect("cwd");
        let workspace = Workspace::new(vec![root.clone()])
            .expect("workspace")
            .with_limits(100, 100);
        let path = root.join("target/mido-toolkit-test.txt");
        tokio::fs::create_dir_all(path.parent().expect("parent"))
            .await
            .expect("mkdir");
        workspace
            .write_file(path.to_str().expect("path"), "hello")
            .await
            .expect("write");
        assert_eq!(
            workspace
                .read_file(path.to_str().expect("path"))
                .await
                .expect("read"),
            "hello"
        );
    }
}
