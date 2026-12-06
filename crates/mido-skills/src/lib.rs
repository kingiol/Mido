use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use thiserror::Error;
use tokio::fs;
use walkdir::WalkDir;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SkillSummary {
    pub id: String,
    pub name: String,
    pub description: String,
    pub source: String,
    pub digest: String,
    pub has_scripts: bool,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SkillPackage {
    pub summary: SkillSummary,
    pub root: PathBuf,
    pub instructions: String,
    pub references: Vec<PathBuf>,
    pub assets: Vec<PathBuf>,
}

#[derive(Debug, Error)]
pub enum SkillError {
    #[error("skill I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid skill: {0}")]
    Invalid(String),
}

pub async fn load_skills_from_directory(
    root: impl AsRef<Path>,
) -> Result<Vec<SkillSummary>, SkillError> {
    let root = root.as_ref().to_path_buf();
    let mut skills = Vec::new();
    let mut entries = fs::read_dir(&root).await?;
    while let Some(entry) = entries.next_entry().await? {
        if !entry.file_type().await?.is_dir() {
            continue;
        }
        let skill_root = entry.path();
        let skill_file = skill_root.join("SKILL.md");
        if !skill_file.exists() {
            continue;
        }
        skills.push(index_skill(&skill_root).await?);
    }
    skills.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(skills)
}

pub async fn index_skill(root: impl AsRef<Path>) -> Result<SkillSummary, SkillError> {
    let root = root.as_ref().to_path_buf();
    let content = fs::read_to_string(root.join("SKILL.md")).await?;
    let (frontmatter, _) = split_frontmatter(&content)?;
    let id = frontmatter.get("id").cloned().unwrap_or_else(|| {
        root.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("skill")
            .into()
    });
    let name = frontmatter
        .get("name")
        .cloned()
        .unwrap_or_else(|| id.clone());
    let description = frontmatter.get("description").cloned().unwrap_or_default();
    let digest = digest_directory(&root).await?;
    let has_scripts = root.join("scripts").is_dir();
    Ok(SkillSummary {
        id,
        name,
        description,
        source: root.to_string_lossy().into_owned(),
        digest,
        has_scripts,
        metadata: frontmatter,
    })
}

pub async fn load_skill(summary: SkillSummary) -> Result<SkillPackage, SkillError> {
    let root = PathBuf::from(&summary.source);
    let content = fs::read_to_string(root.join("SKILL.md")).await?;
    let (_, instructions) = split_frontmatter(&content)?;
    Ok(SkillPackage {
        summary,
        root: root.clone(),
        instructions,
        references: list_files(&root.join("references")).await?,
        assets: list_files(&root.join("assets")).await?,
    })
}

pub fn select_skills<'a>(
    summaries: &'a [SkillSummary],
    query: &str,
    limit: usize,
) -> Vec<&'a SkillSummary> {
    let terms = query
        .to_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut scored = summaries
        .iter()
        .map(|summary| {
            let haystack = format!("{} {}", summary.name, summary.description).to_lowercase();
            let score = terms
                .iter()
                .filter(|term| haystack.contains(term.as_str()))
                .count();
            (summary, score)
        })
        .filter(|(_, score)| *score > 0 || terms.is_empty())
        .collect::<Vec<_>>();
    scored.sort_by(|left, right| {
        right
            .1
            .cmp(&left.1)
            .then_with(|| left.0.id.cmp(&right.0.id))
    });
    scored
        .into_iter()
        .take(limit)
        .map(|(summary, _)| summary)
        .collect()
}

fn split_frontmatter(content: &str) -> Result<(BTreeMap<String, String>, String), SkillError> {
    let mut lines = content.lines();
    if lines.next().map(str::trim) != Some("---") {
        return Ok((BTreeMap::new(), content.to_string()));
    }
    let mut values = BTreeMap::new();
    let mut body_start = 0;
    for (index, line) in content.lines().enumerate().skip(1) {
        if line.trim() == "---" {
            body_start = content
                .lines()
                .take(index + 1)
                .map(|line| line.len() + 1)
                .sum();
            break;
        }
        if let Some((key, value)) = line.split_once(':') {
            values.insert(
                key.trim().to_string(),
                value.trim().trim_matches(['"', '\'']).to_string(),
            );
        }
    }
    if body_start == 0 {
        return Err(SkillError::Invalid("unterminated frontmatter".into()));
    }
    Ok((values, content[body_start..].trim_start().to_string()))
}

async fn list_files(root: &Path) -> Result<Vec<PathBuf>, SkillError> {
    if !root.is_dir() {
        return Ok(Vec::new());
    }
    let mut files = WalkDir::new(root)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| entry.path().to_path_buf())
        .collect::<Vec<_>>();
    files.sort();
    Ok(files)
}

async fn digest_directory(root: &Path) -> Result<String, SkillError> {
    let files = list_files(root).await?;
    let mut hasher = Sha256::new();
    for file in files {
        let relative = file.strip_prefix(root).unwrap_or(&file).to_string_lossy();
        let content = fs::read(&file).await?;
        hasher.update(relative.as_bytes());
        hasher.update((content.len() as u64).to_le_bytes());
        hasher.update(content);
    }
    Ok(format!("sha256:{}", hex::encode(hasher.finalize())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn indexes_and_progressively_loads_skill_resources() {
        let dir = tempdir().expect("tempdir");
        let root = dir.path().join("support");
        fs::create_dir_all(root.join("references"))
            .await
            .expect("references");
        fs::create_dir_all(root.join("assets"))
            .await
            .expect("assets");
        fs::write(root.join("SKILL.md"), "---\nid: support\nname: Support\ndescription: Triage support requests\n---\nUse the support workflow.").await.expect("skill");
        fs::write(root.join("references").join("guide.md"), "guide")
            .await
            .expect("reference");
        let skills = load_skills_from_directory(dir.path())
            .await
            .expect("skills");
        assert_eq!(skills[0].id, "support");
        assert!(!skills[0].digest.is_empty());
        let package = load_skill(skills[0].clone()).await.expect("package");
        assert!(package.instructions.contains("support workflow"));
        assert_eq!(package.references.len(), 1);
    }
}
