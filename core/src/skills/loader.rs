//! Skill loader - parses SKILL.md files from .claude/skills/ directories

use crate::skills::types::{Skill, SkillMetadata};
use std::path::Path;
use tracing;

/// Loads skills from .claude/skills/ directories
pub struct SkillLoader;

impl SkillLoader {
    /// Load all skills from a project path
    /// Searches: <project>/.claude/skills/*/SKILL.md
    pub fn load_from_project(project_path: &Path) -> Vec<Skill> {
        let skills_dir = project_path.join(".claude").join("skills");
        Self::load_from_dir(&skills_dir)
    }

    /// Load skills from a specific directory
    pub fn load_from_dir(skills_dir: &Path) -> Vec<Skill> {
        let mut skills = Vec::new();

        if !skills_dir.exists() || !skills_dir.is_dir() {
            tracing::debug!("Skills directory not found: {}", skills_dir.display());
            return skills;
        }

        let entries = match std::fs::read_dir(skills_dir) {
            Ok(e) => e,
            Err(e) => {
                tracing::warn!("Failed to read skills directory: {}", e);
                return skills;
            }
        };

        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }

            let skill_file = path.join("SKILL.md");
            if !skill_file.exists() {
                continue;
            }

            match Self::parse_skill_file(&skill_file) {
                Ok(skill) => {
                    tracing::info!("Loaded skill: {} (v{})", skill.metadata.name, skill.metadata.version);
                    skills.push(skill);
                }
                Err(e) => {
                    tracing::warn!("Failed to parse {}: {}", skill_file.display(), e);
                }
            }
        }

        skills
    }

    /// Parse a single SKILL.md file with YAML frontmatter
    fn parse_skill_file(path: &Path) -> std::result::Result<Skill, String> {
        let content = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read file: {}", e))?;

        // Split frontmatter from body
        let (metadata, body) = Self::parse_frontmatter(&content)?;

        Ok(Skill {
            metadata,
            content: body,
            source_path: path.to_path_buf(),
        })
    }

    /// Parse YAML frontmatter delimited by ---
    fn parse_frontmatter(content: &str) -> std::result::Result<(SkillMetadata, String), String> {
        let trimmed = content.trim_start();

        if !trimmed.starts_with("---") {
            return Err("No frontmatter found (must start with ---)".to_string());
        }

        // Find the closing ---
        let after_first = &trimmed[3..];
        let end_pos = after_first
            .find("\n---")
            .ok_or_else(|| "No closing --- found for frontmatter".to_string())?;

        let yaml_str = &after_first[..end_pos].trim();
        let body_start = end_pos + 4; // skip \n---
        let body = after_first[body_start..].trim().to_string();

        // Parse YAML frontmatter
        let metadata: SkillMetadata = serde_yaml::from_str(yaml_str)
            .map_err(|e| format!("Failed to parse YAML frontmatter: {}", e))?;

        Ok((metadata, body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_frontmatter_basic() {
        let content = r#"---
name: test-skill
description: A test skill
version: 1.0.0
allowed-tools: [Read, Bash]
---

# Test Skill

Some instructions here."#;

        let (meta, body) = SkillLoader::parse_frontmatter(content).unwrap();
        assert_eq!(meta.name, "test-skill");
        assert_eq!(meta.description, "A test skill");
        assert_eq!(meta.version, "1.0.0");
        assert_eq!(meta.allowed_tools, vec!["Read", "Bash"]);
        assert!(body.contains("# Test Skill"));
    }

    #[test]
    fn test_parse_frontmatter_no_tools() {
        let content = r#"---
name: minimal
description: Minimal skill
version: 0.1.0
---

Body content."#;

        let (meta, body) = SkillLoader::parse_frontmatter(content).unwrap();
        assert_eq!(meta.name, "minimal");
        assert!(meta.allowed_tools.is_empty());
        assert_eq!(body, "Body content.");
    }

    #[test]
    fn test_parse_frontmatter_missing_delimiter() {
        let content = "No frontmatter here";
        assert!(SkillLoader::parse_frontmatter(content).is_err());
    }

    #[test]
    fn test_load_from_project() {
        // Load skills from the actual project .claude/skills/ directory
        let project_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let skills = SkillLoader::load_from_project(project_root);

        // We should find at least the skills defined in .claude/skills/
        assert!(!skills.is_empty(), "Should find at least one skill");

        // Check that deep-research skill is loaded
        let deep_research = skills.iter().find(|s| s.metadata.name == "deep-research");
        assert!(deep_research.is_some(), "Should find deep-research skill");

        let dr = deep_research.unwrap();
        assert!(dr.is_dify_powered(), "deep-research should be Dify-powered");
        assert_eq!(dr.command_name(), "/deep-research");
    }
}
