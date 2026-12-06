use mido_toolkit::InMemoryMemoryStore;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MemoryCandidate {
    pub scope: String,
    pub text: String,
    pub reason: String,
    pub confidence: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_run_id: Option<String>,
}

pub fn extract_memory_candidates(
    text: &str,
    source_run_id: Option<String>,
) -> Vec<MemoryCandidate> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            let normalized = line.to_lowercase();
            let (scope, confidence, reason) = if normalized.starts_with("remember:") {
                ("default", 0.95, "explicit memory request")
            } else if normalized.starts_with("i prefer ") || normalized.starts_with("i like ") {
                ("user", 0.85, "explicit user preference")
            } else if normalized.starts_with("my ") && normalized.contains(" is ") {
                ("user", 0.8, "explicit user fact")
            } else {
                return None;
            };
            let text = line
                .split_once(':')
                .map(|(_, value)| value.trim())
                .filter(|value| !value.is_empty())
                .unwrap_or(line)
                .to_string();
            Some(MemoryCandidate {
                scope: scope.into(),
                text,
                reason: reason.into(),
                confidence,
                source_run_id: source_run_id.clone(),
            })
        })
        .collect()
}

pub fn apply_memory_autowrites(
    store: &mut InMemoryMemoryStore,
    candidates: &[MemoryCandidate],
) -> usize {
    candidates
        .iter()
        .filter(|candidate| candidate.confidence >= 0.8 && !candidate.text.trim().is_empty())
        .map(|candidate| {
            store.write(
                candidate.scope.clone(),
                candidate.text.clone(),
                Some(candidate.reason.clone()),
                candidate.source_run_id.clone(),
                Some(candidate.confidence),
                None,
            );
            1
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_explicit_preferences_and_applies_threshold() {
        let candidates =
            extract_memory_candidates("I prefer Rust\nweather is sunny", Some("run-1".into()));
        assert_eq!(candidates.len(), 1);
        let mut store = InMemoryMemoryStore::default();
        assert_eq!(apply_memory_autowrites(&mut store, &candidates), 1);
        assert_eq!(store.list_scopes(), vec!["user"]);
    }
}
