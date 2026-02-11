//! Router - Smart routing of tasks to appropriate agents

use crate::agents::types::{ExecutionMode, SubagentType};
use crate::config::agents::{get_agent_keywords, get_skill_agent_map};
use crate::skills::Skill;
use regex::Regex;
use std::collections::HashMap;

/// Routing confidence score
#[derive(Debug, Clone)]
pub struct RouteScore {
    pub agent: SubagentType,
    pub confidence: f32,
    pub reason: String,
}

/// Smart router that maps tasks to the most appropriate agent
pub struct Router {
    keyword_patterns: HashMap<SubagentType, Vec<Regex>>,
    skill_map: HashMap<String, SubagentType>,
}

impl Router {
    pub fn new() -> Self {
        let keywords = get_agent_keywords();
        let mut keyword_patterns = HashMap::new();

        for (agent, words) in keywords {
            let patterns: Vec<Regex> = words
                .iter()
                .filter_map(|w| Regex::new(&format!(r"\b{}\b", regex::escape(w))).ok())
                .collect();
            keyword_patterns.insert(agent, patterns);
        }

        let skill_map: HashMap<String, SubagentType> = get_skill_agent_map()
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();

        Self {
            keyword_patterns,
            skill_map,
        }
    }

    /// Register dynamically loaded skills into the router
    pub fn register_skills(&mut self, skills: &[Skill]) {
        for skill in skills {
            let name = &skill.metadata.name;
            // Map skill to agent based on allowed tools heuristic
            let agent = if skill.metadata.allowed_tools.iter().any(|t| t == "Write" || t == "Edit") {
                SubagentType::Coder
            } else if skill.metadata.allowed_tools.iter().any(|t| t == "Bash") && skill.is_dify_powered() {
                SubagentType::Reader // Dify-powered research -> Reader
            } else {
                SubagentType::Reader // Default to Reader
            };

            // Don't overwrite existing static mappings
            if !self.skill_map.contains_key(name) {
                tracing::info!("Router: registered skill /{} -> {:?}", name, agent);
                self.skill_map.insert(name.clone(), agent);
            }
        }
    }

    /// Get all registered skill names
    pub fn skill_names(&self) -> Vec<&str> {
        self.skill_map.keys().map(|s| s.as_str()).collect()
    }

    /// Route a task to the most appropriate agent
    pub fn route(&self, task: &str) -> SubagentType {
        let scores = self.score_all(task);
        scores
            .into_iter()
            .max_by(|a, b| a.confidence.partial_cmp(&b.confidence).unwrap())
            .map(|s| s.agent)
            .unwrap_or(SubagentType::Reader)
    }

    /// Get routing scores for all agents
    pub fn score_all(&self, task: &str) -> Vec<RouteScore> {
        let task_lower = task.to_lowercase();
        let mut scores = Vec::new();

        // Check skill commands first (highest priority)
        for (skill, agent) in &self.skill_map {
            if task_lower.starts_with(&format!("/{}", skill)) {
                scores.push(RouteScore {
                    agent: *agent,
                    confidence: 1.0,
                    reason: format!("Skill command: /{}", skill),
                });
                return scores;
            }
        }

        // Keyword matching
        for (agent, patterns) in &self.keyword_patterns {
            let matches: usize = patterns
                .iter()
                .filter(|p| p.is_match(&task_lower))
                .count();

            if matches > 0 {
                let confidence = (matches as f32 / patterns.len() as f32).min(0.95);
                scores.push(RouteScore {
                    agent: *agent,
                    confidence,
                    reason: format!("{} keyword matches", matches),
                });
            }
        }

        // Default fallback
        if scores.is_empty() {
            scores.push(RouteScore {
                agent: SubagentType::Reader,
                confidence: 0.3,
                reason: "Default fallback".to_string(),
            });
        }

        scores
    }

    /// Recommend an execution mode based on task complexity
    pub fn recommend_mode(&self, task: &str) -> ExecutionMode {
        let task_lower = task.to_lowercase();

        // Multi-step indicators suggest coordinator mode
        let complex_indicators = [
            "and then", "after that", "first", "next", "finally",
            "step 1", "step 2", "multi", "pipeline", "workflow",
        ];
        let complex_count = complex_indicators
            .iter()
            .filter(|i| task_lower.contains(*i))
            .count();

        if complex_count >= 2 {
            return ExecutionMode::Coordinator;
        }

        // Parallel indicators
        let parallel_indicators = [
            "in parallel", "simultaneously", "at the same time",
            "concurrently", "both", "all of",
        ];
        if parallel_indicators.iter().any(|i| task_lower.contains(i)) {
            return ExecutionMode::Parallel;
        }

        ExecutionMode::Single
    }
}

impl Default for Router {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_route_read_task() {
        let router = Router::new();
        let agent = router.route("read the main.rs file and explain it");
        assert_eq!(agent, SubagentType::Reader);
    }

    #[test]
    fn test_route_code_task() {
        let router = Router::new();
        let agent = router.route("implement a new function to parse JSON");
        assert_eq!(agent, SubagentType::Coder);
    }

    #[test]
    fn test_route_review_task() {
        let router = Router::new();
        let agent = router.route("review the code for security issues");
        assert_eq!(agent, SubagentType::Reviewer);
    }

    #[test]
    fn test_route_default_fallback() {
        let router = Router::new();
        let agent = router.route("xyzzy");
        assert_eq!(agent, SubagentType::Reader);
    }

    #[test]
    fn test_recommend_mode_single() {
        let router = Router::new();
        let mode = router.recommend_mode("fix the bug in main.rs");
        assert_eq!(mode, ExecutionMode::Single);
    }

    #[test]
    fn test_recommend_mode_coordinator() {
        let router = Router::new();
        let mode = router.recommend_mode("first analyze the code, and then fix the bug, finally review");
        assert_eq!(mode, ExecutionMode::Coordinator);
    }

    #[test]
    fn test_recommend_mode_parallel() {
        let router = Router::new();
        let mode = router.recommend_mode("run tests and lint in parallel");
        assert_eq!(mode, ExecutionMode::Parallel);
    }
}
