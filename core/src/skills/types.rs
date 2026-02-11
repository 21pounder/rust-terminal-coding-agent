//! Skill type definitions

use serde::{Deserialize, Serialize};

/// Metadata parsed from SKILL.md frontmatter
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillMetadata {
    pub name: String,
    pub description: String,
    pub version: String,
    #[serde(rename = "allowed-tools", default)]
    pub allowed_tools: Vec<String>,
}

/// A loaded skill with metadata and content
#[derive(Debug, Clone)]
pub struct Skill {
    pub metadata: SkillMetadata,
    pub content: String,
    pub source_path: std::path::PathBuf,
}

impl Skill {
    /// Check if this skill uses Dify workflow
    pub fn is_dify_powered(&self) -> bool {
        self.content.contains("Dify") || self.content.contains("dify-client")
    }

    /// Get the skill command name (e.g., "/deep-research")
    pub fn command_name(&self) -> String {
        format!("/{}", self.metadata.name)
    }
}
